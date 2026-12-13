//! Inventory features from ranked ownership and the pinned hero assets.

use std::collections::{BTreeMap, BTreeSet};

use deadlock_data::{Error, Result, array, integer};
use deadlock_guides::select_ability_path;
use serde_json::Value;

use crate::api_inputs::ApiInputs;
use crate::item_effects::{ItemCatalog, LandmarkState, MINIMUM_OBSERVATIONS, relative_net_worth};
use crate::item_imbues::ItemImbues;

const SLOTS: [&str; 3] = ["weapon", "vitality", "spirit"];
// Each pair adds one coefficient to every hero fit.
const MAXIMUM_PAIRS: usize = 32;

#[derive(Debug, Default)]
pub struct HeroProgression {
    bonuses: [Vec<(u32, f64)>; 3],
    levels: Vec<u32>,
    // Each supported imbue item uses the upgrade times of its observed target.
    upgrades: BTreeMap<u64, Vec<f64>>,
}

pub fn read_progressions(
    heroes: &Value,
    inputs: &ApiInputs,
    imbues: &ItemImbues,
) -> Result<BTreeMap<u64, HeroProgression>> {
    let mut result = BTreeMap::new();
    for hero in array(heroes)? {
        let id = integer(hero, "id")?;
        let mut progression = HeroProgression::default();
        for (index, slot) in SLOTS.iter().enumerate() {
            if let Some(rows) = hero["cost_bonuses"][*slot].as_array() {
                for row in rows {
                    let bonus = row["bonus"]
                        .as_f64()
                        .ok_or_else(|| Error::new("Investment bonus must be numeric"))?;
                    progression.bonuses[index]
                        .push((u32::try_from(integer(row, "gold_threshold")?)?, bonus));
                }
                progression.bonuses[index].sort_by_key(|row| row.0);
            }
        }
        if let Some(levels) = hero["level_info"].as_object() {
            for level in levels.values() {
                progression
                    .levels
                    .push(u32::try_from(integer(level, "required_gold")?)?);
            }
            progression.levels.sort_unstable();
        }
        let rows = inputs.ability_rows(&(id, Vec::new()));
        if let Some(path) = select_ability_path(rows)? {
            let mut times = BTreeMap::<_, Vec<_>>::new();
            for (ability, time) in path
                .ability_ids
                .into_iter()
                .zip(path.average_upgrade_times_s)
            {
                times.entry(ability).or_default().push(time);
            }
            for ((_, item), target) in imbues.range((id, 0)..=(id, u64::MAX)) {
                if target.validate().is_ok()
                    && let Some(times) = times.get(&target.ability_id)
                {
                    progression.upgrades.insert(*item, times.clone());
                }
            }
        }
        result.insert(id, progression);
    }
    Ok(result)
}

#[derive(Clone, Debug, Default)]
pub struct InventoryDesign {
    items: usize,
    pairs: Vec<(u64, u64)>,
}

impl InventoryDesign {
    pub fn from_states(states: &[&LandmarkState], catalog: &ItemCatalog) -> Self {
        let mut counts = BTreeMap::<(u64, u64), usize>::new();
        for state in states {
            for (index, first) in state.item_ids.iter().enumerate() {
                for second in &state.item_ids[index + 1..] {
                    *counts
                        .entry((*first.min(second), *first.max(second)))
                        .or_default() += 1;
                }
            }
        }
        let mut pairs = counts
            .into_iter()
            .filter(|(_, n)| *n >= MINIMUM_OBSERVATIONS)
            .collect::<Vec<_>>();
        pairs.sort_unstable_by_key(|(pair, n)| (std::cmp::Reverse(*n), *pair));
        pairs.truncate(MAXIMUM_PAIRS);
        Self {
            items: catalog.items.len(),
            pairs: pairs.into_iter().map(|(pair, _)| pair).collect(),
        }
    }

    pub const fn width(&self) -> usize {
        self.items + self.pairs.len() + SLOTS.len() + 3
    }

    pub fn add_features(
        &self,
        state: &LandmarkState,
        catalog: &ItemCatalog,
        row: &mut Vec<(usize, f64)>,
        offset: usize,
    ) {
        self.visit_features(
            state.hero_id,
            state.landmark_s,
            state.net_worth,
            &state.item_ids,
            catalog,
            |index, value| row.push((offset + index, value)),
        );
    }

    fn visit_features(
        &self,
        hero: u64,
        phase: u32,
        worth: u32,
        items: &[u64],
        catalog: &ItemCatalog,
        mut add: impl FnMut(usize, f64),
    ) {
        let timing = relative_net_worth(worth, phase);
        let progression = catalog.progression.get(&hero);
        let mut spend = [0_u32; 3];
        let mut upgrades = 0_u32;
        let mut expensive = 0.0;
        for id in items {
            if let Some(column) = catalog.column(*id) {
                add(column, timing);
                let asset = &catalog.items[column];
                if let Some(slot) = SLOTS.iter().position(|s| *s == asset.slot) {
                    spend[slot] += asset.cost;
                }
                if asset.tier >= 3 {
                    expensive += 1.0;
                }
                if let Some(times) = progression.and_then(|p| p.upgrades.get(id)) {
                    for time in times {
                        upgrades += u32::from(*time <= f64::from(phase));
                    }
                }
            }
        }
        for (index, (a, b)) in self.pairs.iter().enumerate() {
            if items.contains(a) && items.contains(b) {
                add(self.items + index, 1.0);
            }
        }
        let start = self.items + self.pairs.len();
        if let Some(progression) = progression {
            for (index, thresholds) in progression.bonuses.iter().enumerate() {
                if let Some((_, bonus)) = thresholds
                    .iter()
                    .rev()
                    .find(|(threshold, _)| *threshold <= spend[index])
                {
                    add(start + index, bonus / 100.0);
                }
            }
            let level = progression
                .levels
                .partition_point(|threshold| *threshold <= worth);
            let level = f64::from(u32::try_from(level).unwrap_or(u32::MAX)) / 10.0;
            add(start + 3, f64::from(upgrades) / 4.0);
            add(start + 4, level);
            add(start + 5, level * expensive);
        }
    }

    pub fn effects(&self, coefficients: &[f64], net_worth: u32) -> InventoryEffects {
        InventoryEffects {
            design: self.clone(),
            coefficients: coefficients.to_vec(),
            net_worth,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct InventoryEffects {
    design: InventoryDesign,
    coefficients: Vec<f64>,
    pub(crate) net_worth: u32,
}

impl InventoryEffects {
    #[must_use]
    pub fn score(
        &self,
        hero: u64,
        phase: u32,
        items: &BTreeSet<u64>,
        catalog: &ItemCatalog,
    ) -> f64 {
        if self.coefficients.is_empty() {
            return 0.0;
        }
        let items = items.iter().copied().collect::<Vec<_>>();
        let mut score = 0.0;
        self.design.visit_features(
            hero,
            phase,
            self.net_worth,
            &items,
            catalog,
            |index, value| score += self.coefficients[index] * value,
        );
        score
    }
}
