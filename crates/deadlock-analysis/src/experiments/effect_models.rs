use std::collections::BTreeMap;

use deadlock_data::{Result, count_as_f64};

use crate::counter_items::{CONDITION_SCALE, mean_enemy_spirit_share};
use crate::item_effects::{
    COVARIATES, EffectPenalties, ItemCatalog, LandmarkState, build_feature_row,
    estimate_item_effects, fit_landmark_models, standardized_rank,
};
use crate::landmarks::PHASES;
use crate::refresh_configuration::{ExtractionResources, RunPaths};
use crate::ridge_logistic::{FeatureRow, logistic};
use crate::run_inputs::ResearchSample;
use crate::run_study::RunStudy;

/// One item effect estimate for one hero, phase, and match sample.
#[derive(Debug)]
pub struct ItemEffectRow {
    pub sample: &'static str,
    pub hero_id: u64,
    pub phase_s: u32,
    pub item_id: u64,
    pub item_name: String,
    pub tier: u8,
    pub adoption: f64,
    pub owner_win_rate: f64,
    pub effect: f64,
    pub observations: usize,
}

/// Estimates item effects on two disjoint halves of the development matches.
///
/// Matches with an even identifier form the sample `even`, and the other matches form `odd`.
/// Hero ID 0 identifies the model of all heroes. The test fold is not used.
///
/// # Errors
/// Returns an error when the run, the analysis database, or a model fails.
pub fn estimate_split_item_effects(
    paths: &RunPaths,
    resources: ExtractionResources,
) -> Result<Vec<ItemEffectRow>> {
    let study = RunStudy::load(paths, resources)?;
    let development = study.development();
    let samples = ResearchSample::open(paths, resources, &development)?;
    fit_split_samples(development, &samples, study.catalog())
}

fn fit_split_samples(
    development: Vec<&LandmarkState>,
    samples: &ResearchSample,
    items: &ItemCatalog,
) -> Result<Vec<ItemEffectRow>> {
    let (even, odd): (Vec<_>, Vec<_>) = development
        .into_iter()
        .partition(|state| state.match_id % 2 == 0);
    let mut rows = Vec::new();
    for (sample, states) in [("even", even), ("odd", odd)] {
        eprintln!("Estimating item effects for sample {sample}");
        let (catalog, _) = samples.inputs(&states, items)?;
        let table = estimate_item_effects(&states, &catalog, &PHASES)?;
        for ((hero_id, phase_s), effects) in &table {
            for (column, item) in catalog.items.iter().enumerate() {
                rows.push(ItemEffectRow {
                    sample,
                    hero_id: *hero_id,
                    phase_s: *phase_s,
                    item_id: item.item_id,
                    item_name: item.item_name.clone(),
                    tier: item.tier,
                    adoption: effects.adoption[column],
                    owner_win_rate: effects.owner_win_rates[column],
                    effect: effects.effects[column],
                    observations: effects.observations,
                });
            }
        }
    }
    Ok(rows)
}

/// A match condition that can change the effect of each item.
#[derive(Clone, Copy, Debug)]
pub enum Interaction {
    /// The team lead of the player.
    TeamLead,
    /// The enemy spirit share minus its mean in the development matches.
    EnemySpirit,
    /// The standardized rank minus its mean in the development matches.
    Rank,
}

impl Interaction {
    /// The factor that gives the main term of the condition a standard deviation near 1.
    const fn main_scale(self) -> f64 {
        match self {
            Self::TeamLead | Self::EnemySpirit => CONDITION_SCALE,
            Self::Rank => 1.0,
        }
    }
}

/// One design of the item effect model.
///
/// With an interaction, the model has a main term for the condition value.
/// Each item also has a coefficient on the condition value, multiplied by the scale.
/// A larger scale makes the interaction penalty weaker. A scale of 0 keeps only the main term.
#[derive(Clone, Copy, Debug)]
pub struct EffectModel {
    pub penalties: EffectPenalties,
    pub interaction: Option<(Interaction, f64)>,
}

/// The held-out prediction quality of one effect model design.
///
/// The difference compares the log loss with the first design on the same states.
/// Its standard error treats each match as one independent unit.
#[derive(Debug)]
pub struct ModelResult {
    pub model: EffectModel,
    pub log_loss: f64,
    pub difference: f64,
    pub difference_standard_error: f64,
    pub observations: usize,
}

/// Compares effect model designs by the log loss of match result predictions on the test fold.
///
/// The models use development matches at each phase landmark. Each test state uses
/// its hero model, or the global model when the hero has too few development rows.
/// A lower log loss means better predictions.
///
/// # Errors
/// Returns an error when the run, the analysis database, or a model fails.
pub fn compare_effect_models(
    paths: &RunPaths,
    resources: ExtractionResources,
    designs: &[EffectModel],
) -> Result<Vec<ModelResult>> {
    let study = RunStudy::load(paths, resources)?;
    let (test, development): (Vec<_>, Vec<_>) =
        study.states().iter().partition(|state| state.is_test());
    let count = count_as_f64(u64::try_from(development.len().max(1))?)?;
    let context = ModelContext {
        development: &development,
        test: &test,
        catalog: study.catalog(),
        spirit_mean: mean_enemy_spirit_share(&development)?,
        rank_mean: development
            .iter()
            .map(|state| standardized_rank(state.average_badge))
            .sum::<f64>()
            / count,
    };
    let mut reference = None;
    let mut results = Vec::new();
    for model in designs {
        eprintln!("Testing {model:?}");
        let losses = measure_match_losses(&context, *model)?;
        let reference = reference.get_or_insert_with(|| losses.clone());
        results.push(compare_match_losses(*model, &losses, reference)?);
    }
    Ok(results)
}

/// The states, items, and condition mean that all designs of one comparison share.
struct ModelContext<'a> {
    development: &'a [&'a LandmarkState],
    test: &'a [&'a LandmarkState],
    catalog: &'a ItemCatalog,
    spirit_mean: f64,
    rank_mean: f64,
}

/// Builds the feature row of a state, with item interactions when the design has them.
fn build_model_row(
    state: &LandmarkState,
    context: &ModelContext,
    model: EffectModel,
) -> FeatureRow {
    let mut row = build_feature_row(state, context.catalog);
    if let Some((interaction, scale)) = model.interaction {
        let value = match interaction {
            Interaction::TeamLead => state.team_lead,
            Interaction::EnemySpirit => state.enemy_spirit_share - context.spirit_mean,
            Interaction::Rank => standardized_rank(state.average_badge) - context.rank_mean,
        };
        let offset = COVARIATES + context.catalog.items.len();
        row.features.push((
            offset + context.catalog.items.len(),
            value * interaction.main_scale(),
        ));
        row.features.extend(
            state
                .item_ids
                .iter()
                .filter_map(|item| context.catalog.column(*item))
                .map(|column| (offset + column, value * scale)),
        );
    }
    row
}

/// Returns the summed log loss and the state count of each test match.
fn measure_match_losses(
    context: &ModelContext,
    model: EffectModel,
) -> Result<BTreeMap<u64, (f64, usize)>> {
    let catalog = context.catalog;
    let width = if model.interaction.is_some() {
        COVARIATES + 2 * catalog.items.len() + 1
    } else {
        COVARIATES + catalog.items.len()
    };
    let mut losses = BTreeMap::<u64, (f64, usize)>::new();
    for landmark in PHASES {
        let training = context
            .development
            .iter()
            .filter(|state| state.landmark_s == landmark)
            .map(|state| (state.hero_id, build_model_row(state, context, model)))
            .collect::<Vec<_>>();
        let models = fit_landmark_models(&training, width, model.penalties)?;
        for state in context
            .test
            .iter()
            .filter(|state| state.landmark_s == landmark)
        {
            let row = build_model_row(state, context, model);
            let coefficients = models.heroes.get(&state.hero_id).unwrap_or(&models.global);
            let score = row
                .features
                .iter()
                .map(|(index, value)| coefficients[*index] * value)
                .sum::<f64>();
            let probability = logistic(score).clamp(1e-12, 1.0 - 1e-12);
            let entry = losses.entry(state.match_id).or_default();
            entry.0 -= if state.won {
                probability.ln()
            } else {
                (1.0 - probability).ln()
            };
            entry.1 += 1;
        }
    }
    Ok(losses)
}

fn compare_match_losses(
    model: EffectModel,
    losses: &BTreeMap<u64, (f64, usize)>,
    reference: &BTreeMap<u64, (f64, usize)>,
) -> Result<ModelResult> {
    let observations = losses.values().map(|(_, count)| count).sum::<usize>();
    let states = count_as_f64(u64::try_from(observations)?)?;
    let matches = count_as_f64(u64::try_from(losses.len())?)?;
    let differences = losses
        .iter()
        .map(|(match_id, (loss, _))| loss - reference.get(match_id).map_or(0.0, |(base, _)| *base))
        .collect::<Vec<_>>();
    let mean = differences.iter().sum::<f64>() / matches;
    let variance = differences
        .iter()
        .map(|difference| (difference - mean).powi(2))
        .sum::<f64>()
        / (matches - 1.0).max(1.0);
    Ok(ModelResult {
        model,
        log_loss: losses.values().map(|(loss, _)| loss).sum::<f64>() / states,
        difference: differences.iter().sum::<f64>() / states,
        difference_standard_error: (variance * matches).sqrt() / states,
        observations,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api_inputs::ApiInputs;
    use crate::build_evaluation::create_test_state;
    use crate::database::{AnalysisDatabase, Parameters};
    use crate::inventory_effects::read_progressions;
    use crate::item_effects::ItemAsset;
    use crate::item_imbues::read_imbues;
    use duckdb::types::Value as SqlValue;
    use serde_json::json;

    fn create_split_inputs(odd_target: u64) -> Result<(ResearchSample, ItemCatalog)> {
        let database = AnalysisDatabase::open(
            std::path::Path::new(":memory:"),
            ExtractionResources {
                memory_limit_mb: 128,
                threads: 1,
            },
        )?;
        database.execute(
            "CREATE TABLE match_folds AS SELECT i AS match_id, 'development' AS fold FROM range(40) AS matches(i);
            CREATE TABLE purchases AS
            SELECT i AS match_id, 1 AS hero_id, 42 AS item_id, 80 AS average_badge,
                false AS calibration, 1 AS item_purchase_ordinal, 500 AS buy_time,
                8000 AS own_net_worth_at_buy,
                CASE WHEN i%2=0 THEN 101 ELSE $odd_target END AS imbued_ability_id
            FROM range(20) AS matches(i)",
            &Parameters::from([("odd_target".into(), SqlValue::UBigInt(odd_target))]),
        )?;
        let parameters = Parameters::from([
            ("minimum_badge".into(), SqlValue::UInt(60)),
            ("maximum_badge".into(), SqlValue::UInt(110)),
        ]);
        let mut catalog = ItemCatalog::new(vec![ItemAsset {
            item_id: 42,
            item_name: "Item".into(),
            class_name: "item".into(),
            tier: 3,
            cost: 3200,
            component_items_json: "[]".into(),
            slot: "spirit".into(),
            is_active: false,
        }])?;
        let heroes = json!([{"id":1}]);
        let orders = ApiInputs::from_orders(
            1,
            vec![json!({
                "abilities": [101,102,103,104,101,101,101,102,102,102,103,103,103,104,104,104],
                "avg_upgrade_times_s": vec![300; 16],
                "matches":20,"wins":10,"losses":10,
            })],
        );
        let imbues = read_imbues(&database, &parameters, true)?;
        assert_eq!(imbues[&(1, 42)].validate().is_ok(), odd_target == 101);
        catalog.progression = read_progressions(&heroes, &orders, &imbues)?;
        Ok((
            ResearchSample::from_database(database, parameters, heroes),
            catalog,
        ))
    }

    #[test]
    fn isolate_ten_imbue_purchases_in_each_sample() -> Result<()> {
        let mut states = (0..40).map(create_test_state).collect::<Vec<_>>();
        for state in &mut states {
            state.fold = "development".into();
            if state.match_id < 20 {
                state.item_ids.push(42);
            }
            state.won = state.match_id < 20;
        }
        let development = states.iter().collect::<Vec<_>>();
        let (samples, items) = create_split_inputs(101)?;
        let (changed_samples, changed_items) = create_split_inputs(102)?;
        let even = development
            .iter()
            .copied()
            .filter(|state| state.match_id % 2 == 0)
            .collect::<Vec<_>>();
        let combined = estimate_item_effects(&even, &items, &PHASES)?;
        let changed = estimate_item_effects(&even, &changed_items, &PHASES)?;
        assert_ne!(combined[&(0, 1800)].effects, changed[&(0, 1800)].effects);
        let first = fit_split_samples(development.clone(), &samples, &items)?;
        let second = fit_split_samples(development, &changed_samples, &changed_items)?;
        assert_eq!(first.len(), 2);
        assert_eq!(second.len(), 2);
        for (initial, revised) in first.iter().zip(second) {
            assert_eq!(initial.observations, 20);
            assert_eq!(initial.effect.to_bits(), revised.effect.to_bits());
            assert_eq!(
                initial.effect.to_bits(),
                changed[&(0, 1800)].effects[0].to_bits()
            );
        }
        Ok(())
    }
}
