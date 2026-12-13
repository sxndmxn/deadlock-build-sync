use std::collections::{BTreeMap, BTreeSet};

use deadlock_data::{Error, Result, count_as_f64};
use serde::Deserialize;

use crate::inventory_effects::{HeroProgression, InventoryDesign, InventoryEffects};
use crate::ridge_logistic::{FeatureRow, fit_ridge_logistic};

/// Covariates before the item columns: intercept, relative net worth, team lead, rank, and relative owned item cost.
pub const COVARIATES: usize = 5;
/// Held-out log loss selected these penalties on three patches. See `docs/research-log.md` (E2).
const GLOBAL_ITEM_PENALTY: f64 = 200.0;
const GLOBAL_COVARIATE_PENALTY: f64 = 1e-4;
const HERO_ITEM_PENALTY: f64 = 300.0;
const HERO_COVARIATE_PENALTY: f64 = 1.0;
/// The smallest number of landmark rows that supports a hero model, and the smallest number
/// of owner matches that supports an additional build.
pub const MINIMUM_OBSERVATIONS: usize = 100;
/// Items of this shop tier and above are the expensive items that define a build.
pub const EXPENSIVE_TIER: u8 = 3;

/// One player at one landmark time, with the items that the player owns.
#[derive(Clone, Debug, Deserialize)]
pub struct LandmarkState {
    pub match_id: u64,
    pub player_slot: u32,
    pub team_id: i32,
    pub hero_id: u64,
    pub fold: String,
    pub landmark_s: u32,
    pub won: bool,
    pub average_badge: u32,
    pub net_worth: u32,
    pub owned_cost: u32,
    pub team_lead: f64,
    pub item_ids: Vec<u64>,
    /// Each subject on a team shares the inventory of the opposing team.
    pub enemy_item_ids: std::sync::Arc<[u64]>,
    /// The mean share of item spend on spirit items for the enemy heroes in development matches.
    pub enemy_spirit_share: f64,
}

/// The fold of the held-out test matches.
pub const TEST_FOLD: &str = "test";

impl LandmarkState {
    /// Returns true when the state belongs to the held-out test fold.
    #[must_use]
    pub fn is_test(&self) -> bool {
        self.fold == TEST_FOLD
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct ItemAsset {
    pub item_id: u64,
    pub item_name: String,
    pub class_name: String,
    pub tier: u8,
    pub cost: u32,
    pub component_items_json: String,
    pub slot: String,
    #[serde(default)]
    pub is_active: bool,
}

impl ItemAsset {
    pub(crate) fn from_shop_row(item: &serde_json::Value) -> Result<Self> {
        let item_id = deadlock_data::integer(item, "id")?;
        let components = match item.get("component_items") {
            None | Some(serde_json::Value::Null) => "[]".to_owned(),
            Some(value) => serde_json::to_string(deadlock_data::array(value)?)?,
        };
        Ok(Self {
            item_id,
            item_name: item["name"]
                .as_str()
                .map_or_else(|| format!("Item {item_id}"), str::to_owned),
            class_name: item["class_name"].as_str().unwrap_or_default().into(),
            tier: u8::try_from(deadlock_data::integer(item, "item_tier")?)?,
            cost: u32::try_from(deadlock_data::integer(item, "cost")?)?,
            slot: item["item_slot_type"]
                .as_str()
                .unwrap_or("unknown")
                .to_lowercase(),
            component_items_json: components,
            is_active: item["is_active_item"] == true || item["activation"] == "active",
        })
    }
}

/// Shop items in a fixed column order, with the components of each upgrade.
#[derive(Debug)]
pub struct ItemCatalog {
    pub items: Vec<ItemAsset>,
    pub components: BTreeMap<u64, Vec<u64>>,
    columns: BTreeMap<u64, usize>,
    pub(crate) progression: BTreeMap<u64, HeroProgression>,
}

impl ItemCatalog {
    /// # Errors
    /// Returns an error when an item lists malformed components.
    pub fn new(items: Vec<ItemAsset>) -> Result<Self> {
        let by_class = items
            .iter()
            .map(|item| (item.class_name.as_str(), item.item_id))
            .collect::<BTreeMap<_, _>>();
        let mut components = BTreeMap::new();
        for item in &items {
            let names: Vec<String> = serde_json::from_str(&item.component_items_json)?;
            components.insert(
                item.item_id,
                names
                    .iter()
                    .filter_map(|name| by_class.get(name.as_str()).copied())
                    .collect(),
            );
        }
        let direct: BTreeMap<u64, Vec<u64>> = components;
        let mut components = BTreeMap::new();
        for item in &items {
            let mut pending = direct[&item.item_id].clone();
            let mut prerequisites = BTreeSet::new();
            while let Some(component) = pending.pop() {
                if component == item.item_id {
                    return Err(Error::new("Item upgrade components contain a cycle"));
                }
                if prerequisites.insert(component) {
                    pending.extend(&direct[&component]);
                }
            }
            components.insert(item.item_id, prerequisites.into_iter().collect());
        }
        let columns = items
            .iter()
            .enumerate()
            .map(|(index, item)| (item.item_id, index))
            .collect();
        Ok(Self {
            items,
            components,
            columns,
            progression: BTreeMap::new(),
        })
    }

    #[must_use]
    pub fn column(&self, item_id: u64) -> Option<usize> {
        self.columns.get(&item_id).copied()
    }

    #[must_use]
    pub fn asset(&self, item_id: u64) -> Option<&ItemAsset> {
        self.column(item_id).map(|index| &self.items[index])
    }

    #[must_use]
    pub fn cost(&self, items: &BTreeSet<u64>) -> u32 {
        items
            .iter()
            .filter_map(|item| self.asset(*item))
            .map(|asset| asset.cost)
            .sum()
    }
}

/// Item effects, adoption, and typical item spend for one hero at one landmark.
#[derive(Clone, Debug)]
pub struct HeroLandmarkEffects {
    pub effects: Vec<f64>,
    pub adoption: Vec<f64>,
    pub owner_win_rates: Vec<f64>,
    pub median_spend: u32,
    pub inventory: InventoryEffects,
    pub observations: usize,
}

pub type EffectTable = BTreeMap<(u64, u32), HeroLandmarkEffects>;

/// The effect table key for the values of all heroes together. Hero IDs start at 1.
pub const ALL_HEROES: u64 = 0;

/// The covariate features of a state: intercept, relative net worth, team lead, rank, and relative owned item cost.
///
/// Every model of the crate starts its feature row with these columns.
#[must_use]
pub fn covariate_features(state: &LandmarkState) -> [(usize, f64); COVARIATES] {
    [
        (0, 1.0),
        (1, relative_net_worth(state.net_worth, state.landmark_s)),
        (2, state.team_lead),
        (3, standardized_rank(state.average_badge)),
        (4, relative_net_worth(state.owned_cost, state.landmark_s)),
    ]
}

/// Converts a landmark state to model features.
///
/// Relative net worth is the logarithm of net worth divided by 20 souls per second.
#[must_use]
pub fn build_feature_row(state: &LandmarkState, catalog: &ItemCatalog) -> FeatureRow {
    let mut features = covariate_features(state).to_vec();
    features.extend(
        state
            .item_ids
            .iter()
            .filter_map(|item| catalog.column(*item))
            .map(|column| (COVARIATES + column, 1.0)),
    );
    FeatureRow {
        features,
        label: if state.won { 1.0 } else { 0.0 },
    }
}

#[must_use]
pub fn relative_net_worth(net_worth: u32, landmark_s: u32) -> f64 {
    f64::from(net_worth.max(1)).ln() - (f64::from(landmark_s.max(1)) * 20.0).ln()
}

/// Converts an average match badge to a rank covariate: 0 at badge 80, and 1 for each 20 badges.
#[must_use]
pub fn standardized_rank(average_badge: u32) -> f64 {
    (f64::from(average_badge) - 80.0) / 20.0
}

/// Ridge penalties on item coefficients. A larger penalty pulls harder toward the prior.
///
/// The global model pulls toward zero. Each hero model pulls toward the global model.
#[derive(Clone, Copy, Debug)]
pub struct EffectPenalties {
    pub global_item: f64,
    pub hero_item: f64,
}

/// The ridge penalties of installed builds.
pub const DEFAULT_PENALTIES: EffectPenalties = EffectPenalties {
    global_item: GLOBAL_ITEM_PENALTY,
    hero_item: HERO_ITEM_PENALTY,
};

/// All coefficients of the global model and each hero model at one landmark.
#[derive(Debug)]
pub struct LandmarkModels {
    pub global: Vec<f64>,
    pub heroes: BTreeMap<u64, Vec<f64>>,
}

/// Fits the global model and each hero model with sufficient rows.
///
/// # Errors
/// Returns an error when a model cannot be fitted.
pub fn fit_landmark_models(
    rows: &[(u64, FeatureRow)],
    width: usize,
    penalties: EffectPenalties,
) -> Result<LandmarkModels> {
    let hero_columns = rows
        .iter()
        .map(|(hero, _)| *hero)
        .collect::<BTreeSet<_>>()
        .into_iter()
        .skip(1)
        .enumerate()
        .map(|(index, hero)| (hero, width + index))
        .collect::<BTreeMap<_, _>>();
    let global_rows = rows
        .iter()
        .map(|(hero, row)| {
            let mut row = row.clone();
            if let Some(column) = hero_columns.get(hero) {
                row.features.push((*column, 1.0));
            }
            row
        })
        .collect::<Vec<_>>();
    let mut penalty = build_penalty(width, GLOBAL_COVARIATE_PENALTY, penalties.global_item);
    penalty.resize(width + hero_columns.len(), GLOBAL_COVARIATE_PENALTY);
    let coefficients = fit_ridge_logistic(
        &global_rows.iter().collect::<Vec<_>>(),
        &vec![0.0; penalty.len()],
        &penalty,
    )?
    .coefficients;
    let global = coefficients[..width].to_vec();
    let mut heroes = BTreeMap::new();
    let hero_ids = rows.iter().map(|(hero, _)| *hero).collect::<BTreeSet<_>>();
    for hero in hero_ids {
        let hero_rows = rows
            .iter()
            .filter(|(owner, _)| *owner == hero)
            .map(|(_, row)| row)
            .collect::<Vec<_>>();
        if hero_rows.len() < MINIMUM_OBSERVATIONS {
            continue;
        }
        let mut prior = global.clone();
        if let Some(column) = hero_columns.get(&hero) {
            prior[0] += coefficients[*column];
        }
        let fit = fit_ridge_logistic(
            &hero_rows,
            &prior,
            &build_penalty(width, HERO_COVARIATE_PENALTY, penalties.hero_item),
        )?;
        heroes.insert(hero, fit.coefficients);
    }
    Ok(LandmarkModels { global, heroes })
}

/// Estimates item effects for each hero and landmark.
///
/// A global model for all heroes gives the prior. Each hero model pulls its item
/// coefficients toward the global values, so heroes with few matches inherit the
/// global estimate and heroes with many matches use their own data.
///
/// # Errors
/// Returns an error when a model cannot be fitted.
pub fn estimate_item_effects(
    states: &[&LandmarkState],
    catalog: &ItemCatalog,
    landmarks: &[u32],
) -> Result<EffectTable> {
    estimate_item_effects_with_penalties(states, catalog, landmarks, DEFAULT_PENALTIES)
}

/// Estimates item effects with specified ridge penalties.
///
/// # Errors
/// Returns an error when a model cannot be fitted.
pub fn estimate_item_effects_with_penalties(
    states: &[&LandmarkState],
    catalog: &ItemCatalog,
    landmarks: &[u32],
    penalties: EffectPenalties,
) -> Result<EffectTable> {
    // The landmarks are independent, so each one uses its own thread.
    std::thread::scope(|scope| {
        let estimates = landmarks
            .iter()
            .map(|landmark| {
                scope
                    .spawn(move || estimate_landmark_effects(states, catalog, *landmark, penalties))
            })
            .collect::<Vec<_>>();
        let mut table = EffectTable::new();
        for estimate in estimates {
            table.extend(
                estimate
                    .join()
                    .map_err(|_| Error::new("Item effect estimation stopped unexpectedly"))??,
            );
        }
        Ok(table)
    })
}

fn estimate_landmark_effects(
    states: &[&LandmarkState],
    catalog: &ItemCatalog,
    landmark: u32,
    penalties: EffectPenalties,
) -> Result<EffectTable> {
    let item_end = COVARIATES + catalog.items.len();
    let states = states
        .iter()
        .copied()
        .filter(|state| state.landmark_s == landmark)
        .collect::<Vec<_>>();
    if states.is_empty() {
        return Ok(EffectTable::new());
    }
    let design = InventoryDesign::from_states(&states, catalog);
    let selected = states
        .iter()
        .map(|state| {
            let mut row = build_feature_row(state, catalog);
            design.add_features(state, catalog, &mut row.features, item_end);
            (state.hero_id, row)
        })
        .collect::<Vec<_>>();
    let models = fit_landmark_models(&selected, item_end + design.width(), penalties)?;
    let mut table = EffectTable::new();
    for (hero, coefficients) in std::iter::once((&ALL_HEROES, &models.global)).chain(&models.heroes)
    {
        let rows = selected
            .iter()
            .filter(|(id, _)| *hero == ALL_HEROES || id == hero)
            .map(|(_, row)| row)
            .collect::<Vec<_>>();
        let mut effects =
            summarize_hero(&rows, coefficients[COVARIATES..item_end].to_vec(), catalog)?;
        let mut worths = states
            .iter()
            .filter(|s| *hero == ALL_HEROES || s.hero_id == *hero)
            .map(|s| s.net_worth)
            .collect::<Vec<_>>();
        worths.sort_unstable();
        effects.inventory = design.effects(&coefficients[item_end..], worths[worths.len() / 2]);
        table.insert((*hero, landmark), effects);
    }
    Ok(table)
}

fn build_penalty(width: usize, covariate: f64, item: f64) -> Vec<f64> {
    (0..width)
        .map(|index| if index < COVARIATES { covariate } else { item })
        .collect()
}

/// Summarizes the item adoption, owner win rates, and median spend of the rows, with the given
/// item effects.
///
/// # Errors
/// Returns an error when the rows are empty.
pub fn summarize_hero(
    rows: &[&FeatureRow],
    effects: Vec<f64>,
    catalog: &ItemCatalog,
) -> Result<HeroLandmarkEffects> {
    let count = catalog.items.len();
    let mut owners = vec![0_usize; count];
    let mut winners = vec![0_usize; count];
    let mut spends = Vec::with_capacity(rows.len());
    for row in rows {
        let mut spend = 0_u32;
        for (index, _) in row
            .features
            .iter()
            .filter(|(index, _)| (COVARIATES..COVARIATES + count).contains(index))
        {
            owners[index - COVARIATES] += 1;
            if row.label > 0.5 {
                winners[index - COVARIATES] += 1;
            }
            spend += catalog.items[index - COVARIATES].cost;
        }
        spends.push(spend);
    }
    spends.sort_unstable();
    let median_spend = *spends
        .get(spends.len() / 2)
        .ok_or_else(|| Error::new("Hero landmark has no observations"))?;
    let total = count_as_f64(u64::try_from(rows.len())?)?;
    Ok(HeroLandmarkEffects {
        effects,
        adoption: owners
            .iter()
            .map(|owners| Ok(count_as_f64(u64::try_from(*owners)?)? / total))
            .collect::<Result<_>>()?,
        owner_win_rates: owners
            .iter()
            .zip(&winners)
            .map(|(owners, winners)| {
                if *owners == 0 {
                    return Ok(0.0);
                }
                Ok(
                    count_as_f64(u64::try_from(*winners)?)?
                        / count_as_f64(u64::try_from(*owners)?)?,
                )
            })
            .collect::<Result<_>>()?,
        median_spend,
        inventory: InventoryEffects::default(),
        observations: rows.len(),
    })
}
