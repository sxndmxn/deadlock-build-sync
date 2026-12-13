use std::collections::{BTreeMap, BTreeSet};

use deadlock_data::{Error, Result, count_as_f64};
use deadlock_guides::{BuildContrast, BuildEvaluation, Confidence};

use crate::build_assembly::{ItemScoring, assemble_build, assemble_build_with_scoring};
use crate::build_evaluation::{
    ContrastSample, MINIMUM_OBSERVATIONS, evaluate_agreements, evaluate_build,
    evaluate_pooled_builds, fit_contrast, has_independent_variation, measure_agreement,
    measure_contrast_samples,
};
use crate::build_variants::VariantSelection;
use crate::item_effects::{EffectTable, LandmarkState, covariate_features, estimate_item_effects};
use crate::landmarks::{EVALUATION_LANDMARKS, LATE_PHASES, PHASES};
use crate::refresh_configuration::{ExtractionResources, RunPaths};
use crate::ridge_logistic::CoefficientEstimate;
use crate::ridge_logistic::{FeatureRow, fit_ridge_logistic};
use crate::run_study::RunStudy;

use super::mix;

/// The held-out test result of one item score rule over all heroes.
#[derive(Debug)]
pub struct ScoringResult {
    pub scoring: ItemScoring,
    pub pooled: BuildEvaluation,
    pub heroes: usize,
    pub strong: usize,
    pub moderate: usize,
    pub limited: usize,
    /// The median adoption of CORE items at the phase that added them.
    pub median_core_adoption: f64,
    /// The share of CORE items with an adoption below 3% at the phase that added them.
    pub rare_core_share: f64,
}

/// The adoption below which an item is rare in the scoring comparison.
const RARE_ADOPTION: f64 = 0.03;

/// Compares item score rules on the held-out test fold of one run.
///
/// The item effects come from development matches once. Each rule assembles
/// the build of every hero from these effects. One pooled model then tests all
/// builds of the rule. Each hero test also gives a confidence label.
///
/// # Errors
/// Returns an error when the run, the analysis database, or a model fails.
pub fn compare_item_scoring(
    paths: &RunPaths,
    resources: ExtractionResources,
    rules: &[ItemScoring],
) -> Result<Vec<ScoringResult>> {
    let study = RunStudy::load(paths, resources)?;
    let test = study.test();
    let effects = study.development_effects()?;
    let mut test_by_hero = BTreeMap::<u64, Vec<&LandmarkState>>::new();
    for state in test {
        test_by_hero.entry(state.hero_id).or_default().push(state);
    }
    rules
        .iter()
        .map(|scoring| test_item_scoring(*scoring, &test_by_hero, effects, &study))
        .collect()
}

fn test_item_scoring(
    scoring: ItemScoring,
    test_by_hero: &BTreeMap<u64, Vec<&LandmarkState>>,
    effects: &EffectTable,
    study: &RunStudy,
) -> Result<ScoringResult> {
    eprintln!("Testing effect scale {}", scoring.effect_scale);
    let mut adoptions = Vec::new();
    let builds = test_by_hero
        .iter()
        .filter_map(|(hero_id, states)| {
            let build = assemble_build_with_scoring(
                *hero_id,
                effects,
                study.catalog(),
                study.development_medians(),
                scoring,
            )?;
            adoptions.extend(build.core.iter().map(|item| item.adoption));
            Some((states.clone(), build.phase_sets))
        })
        .collect::<Vec<_>>();
    adoptions.sort_by(f64::total_cmp);
    let rare = adoptions
        .iter()
        .filter(|adoption| **adoption < RARE_ADOPTION)
        .count();
    let mut result = ScoringResult {
        scoring,
        pooled: evaluate_pooled_builds(&builds, study.catalog())?,
        heroes: builds.len(),
        strong: 0,
        moderate: 0,
        limited: 0,
        median_core_adoption: adoptions.get(adoptions.len() / 2).copied().unwrap_or(0.0),
        rare_core_share: count_as_f64(u64::try_from(rare)?)?
            / count_as_f64(u64::try_from(adoptions.len().max(1))?)?,
    };
    for (states, phase_sets) in &builds {
        match evaluate_build(states, phase_sets, study.catalog())?.confidence {
            Confidence::Strong => result.strong += 1,
            Confidence::Moderate => result.moderate += 1,
            Confidence::Limited => result.limited += 1,
        }
    }
    Ok(result)
}

/// The held-out association of two build agreements with the match result in one model.
#[derive(Debug)]
pub struct AgreementPair {
    pub base: CoefficientEstimate,
    pub alternative: CoefficientEstimate,
    pub heroes: usize,
    pub observations: usize,
}

/// Tests whether variant agreement predicts the match result beyond main build agreement.
///
/// The builds come from development matches, as in production. For each test state of a hero
/// with variants, the model uses the main agreement and the largest variant agreement.
///
/// # Errors
/// Returns an error when the run, the analysis database, or a model fails.
pub fn compare_variant_agreement(
    paths: &RunPaths,
    resources: ExtractionResources,
    selection: VariantSelection,
) -> Result<AgreementPair> {
    let study = RunStudy::load(paths, resources)?;
    let catalog = study.catalog();
    let test = study.test();
    let context = crate::hero_assembly::AssemblyContext {
        effects: study.development_effects()?,
        development_effects: study.development_effects()?,
        catalog,
        medians: study.development_medians(),
        development_medians: study.development_medians(),
        selection,
    };
    let mut samples = Vec::new();
    let mut heroes = 0;
    let hero_ids = test
        .iter()
        .map(|state| state.hero_id)
        .collect::<BTreeSet<_>>();
    for hero_id in hero_ids {
        let states = study
            .states()
            .iter()
            .filter(|s| s.hero_id == hero_id)
            .collect::<Vec<_>>();
        let assembly = crate::hero_assembly::DevelopmentBuilds::select(hero_id, &states, &context)?;
        let Some(main) = assembly.main else {
            continue;
        };
        let variants = assembly.variants;
        if variants.is_empty() {
            continue;
        }
        heroes += 1;
        for state in test
            .iter()
            .copied()
            .filter(|state| state.hero_id == hero_id)
        {
            let base = measure_agreement(state, &main.phase_sets, catalog);
            let alternative = variants
                .iter()
                .filter_map(|variant| measure_agreement(state, &variant.build.phase_sets, catalog))
                .max_by(f64::total_cmp);
            if let (Some(base), Some(alternative)) = (base, alternative) {
                samples.push((state, base, alternative));
            }
        }
    }
    fit_agreement_pair(&samples, heroes)
}

/// Tests whether agreement with builds of one score rule predicts the match result beyond
/// agreement with builds of another score rule.
///
/// Both builds of each hero come from development matches. The test states are held out.
///
/// # Errors
/// Returns an error when the run, the analysis database, or a model fails.
pub fn compare_scoring_pair(
    paths: &RunPaths,
    resources: ExtractionResources,
    base: ItemScoring,
    alternative: ItemScoring,
) -> Result<AgreementPair> {
    if base.effect_scale.partial_cmp(&alternative.effect_scale) == Some(std::cmp::Ordering::Equal)
        && base.adoption_floor.partial_cmp(&alternative.adoption_floor)
            == Some(std::cmp::Ordering::Equal)
    {
        return Err(Error::new(
            "The comparison requires two different scoring rules",
        ));
    }
    let study = RunStudy::load(paths, resources)?;
    let (samples, heroes) = build_scoring_samples(&study, base, alternative)?;
    fit_agreement_pair(&samples, heroes)
}

/// Returns the z value of the alternative agreement after a random move within hero and landmark.
///
/// For each seed, the alternative agreements move between test states of the same hero and
/// landmark in a fixed pseudo-random order. The move removes their relation to the result.
/// With correct standard errors, the z values follow a standard normal distribution.
///
/// # Errors
/// Returns an error when the run, the analysis database, or a model fails.
pub fn measure_pair_placebo(
    paths: &RunPaths,
    resources: ExtractionResources,
    base: ItemScoring,
    alternative: ItemScoring,
    seeds: &[u64],
) -> Result<Vec<f64>> {
    let study = RunStudy::load(paths, resources)?;
    let (samples, heroes) = build_scoring_samples(&study, base, alternative)?;
    let mut groups = BTreeMap::<(u64, u32), Vec<usize>>::new();
    for (index, (state, _, _)) in samples.iter().enumerate() {
        groups
            .entry((state.hero_id, state.landmark_s))
            .or_default()
            .push(index);
    }
    seeds
        .iter()
        .map(|seed| {
            let mut moved = samples.clone();
            for indices in groups.values() {
                let mut order = indices.clone();
                order.sort_by_key(|index| {
                    let state = samples[*index].0;
                    mix(seed ^ state.match_id ^ (u64::from(state.player_slot) << 48))
                });
                for (target, source) in indices.iter().zip(&order) {
                    moved[*target].2 = samples[*source].2;
                }
            }
            let pair = fit_agreement_pair(&moved, heroes)?;
            Ok(pair.alternative.coefficient / pair.alternative.standard_error)
        })
        .collect()
}

/// One test state with a base value and an alternative value.
type AgreementSample<'a> = (&'a LandmarkState, f64, f64);

/// Returns the test states with the agreements of two score rules, and the hero count.
fn build_scoring_samples(
    study: &RunStudy,
    base: ItemScoring,
    alternative: ItemScoring,
) -> Result<(Vec<AgreementSample<'_>>, usize)> {
    let catalog = study.catalog();
    let test = study.test();
    let effects = study.development_effects()?;
    let mut samples = Vec::new();
    let mut heroes = 0;
    let hero_ids = test
        .iter()
        .map(|state| state.hero_id)
        .collect::<BTreeSet<_>>();
    for hero_id in hero_ids {
        let assemble = |scoring| {
            assemble_build_with_scoring(
                hero_id,
                effects,
                catalog,
                study.development_medians(),
                scoring,
            )
        };
        let (Some(base_build), Some(alternative_build)) = (assemble(base), assemble(alternative))
        else {
            continue;
        };
        heroes += 1;
        for state in test
            .iter()
            .copied()
            .filter(|state| state.hero_id == hero_id)
        {
            if let (Some(first), Some(second)) = (
                measure_agreement(state, &base_build.phase_sets, catalog),
                measure_agreement(state, &alternative_build.phase_sets, catalog),
            ) {
                samples.push((state, first, second));
            }
        }
    }
    Ok((samples, heroes))
}

/// Fits one model with two agreements, the covariates, and landmark terms.
fn fit_agreement_pair(samples: &[AgreementSample<'_>], heroes: usize) -> Result<AgreementPair> {
    // Hero and landmark indicators keep differences between heroes out of the agreement coefficients.
    let hero_columns = samples
        .iter()
        .map(|(state, _, _)| (state.hero_id, state.landmark_s))
        .collect::<BTreeSet<_>>()
        .into_iter()
        .skip(1)
        .enumerate()
        .map(|(offset, group)| {
            (
                group,
                crate::item_effects::COVARIATES + 1 + EVALUATION_LANDMARKS.len() + offset,
            )
        })
        .collect::<BTreeMap<_, _>>();
    let rows = samples
        .iter()
        .map(|(state, base, alternative)| {
            let mut features = covariate_features(state).to_vec();
            features.extend([
                (crate::item_effects::COVARIATES, *base),
                (crate::item_effects::COVARIATES + 1, *alternative),
            ]);
            if let Some(position) = EVALUATION_LANDMARKS
                .iter()
                .position(|landmark| *landmark == state.landmark_s)
                .filter(|position| *position > 0)
            {
                features.push((crate::item_effects::COVARIATES + 1 + position, 1.0));
            }
            if let Some(column) = hero_columns.get(&(state.hero_id, state.landmark_s)) {
                features.push((*column, 1.0));
            }
            FeatureRow {
                features,
                label: if state.won { 1.0 } else { 0.0 },
            }
        })
        .collect::<Vec<_>>();
    let matches = samples
        .iter()
        .map(|(state, _, _)| state.match_id)
        .collect::<Vec<_>>();
    let width =
        crate::item_effects::COVARIATES + 1 + EVALUATION_LANDMARKS.len() + hero_columns.len();
    let references = rows.iter().collect::<Vec<_>>();
    if rows.len() < MINIMUM_OBSERVATIONS
        || !has_independent_variation(&references, width, crate::item_effects::COVARIATES + 1)
    {
        return Err(Error::new(
            "Comparison unavailable. The model requires 200 states and independent variation in the alternative agreement",
        ));
    }
    let fit = fit_ridge_logistic(&references, &vec![0.0; width], &vec![1.0; width])?;
    let interaction = |index| -> Result<CoefficientEstimate> {
        Ok(CoefficientEstimate {
            coefficient: fit.coefficients[index],
            standard_error: fit.clustered_standard_error(index, &references, &matches)?,
        })
    };
    Ok(AgreementPair {
        base: interaction(crate::item_effects::COVARIATES)?,
        alternative: interaction(crate::item_effects::COVARIATES + 1)?,
        heroes,
        observations: rows.len(),
    })
}

/// The held-out test of one hero's main build on two halves of the test matches.
#[derive(Debug)]
pub struct LabelHalves {
    pub hero_id: u64,
    pub even: BuildEvaluation,
    pub odd: BuildEvaluation,
}

/// Tests each hero's main build separately on test matches with even and odd identifiers.
///
/// The build comes from development matches, as in production. Similar results on both halves
/// show that the per-hero confidence label is reliable.
///
/// # Errors
/// Returns an error when the run, the analysis database, or a model fails.
pub fn measure_label_halves(
    paths: &RunPaths,
    resources: ExtractionResources,
) -> Result<Vec<LabelHalves>> {
    let study = RunStudy::load(paths, resources)?;
    let catalog = study.catalog();
    let test = study.test();
    let effects = study.development_effects()?;
    let hero_ids = test
        .iter()
        .map(|state| state.hero_id)
        .collect::<BTreeSet<_>>();
    let mut results = Vec::new();
    for hero_id in hero_ids {
        let Some(build) = assemble_build(hero_id, effects, catalog, study.development_medians())
        else {
            continue;
        };
        let (even, odd): (Vec<_>, Vec<_>) = test
            .iter()
            .copied()
            .filter(|state| state.hero_id == hero_id)
            .partition(|state| state.match_id % 2 == 0);
        results.push(LabelHalves {
            hero_id,
            even: evaluate_build(&even, &build.phase_sets, catalog)?,
            odd: evaluate_build(&odd, &build.phase_sets, catalog)?,
        });
    }
    Ok(results)
}

/// The pooled held-out test of one score rule at one test landmark.
#[derive(Debug)]
pub struct LandmarkAgreement {
    pub scoring: ItemScoring,
    pub landmark_s: u32,
    pub evaluation: BuildEvaluation,
}

/// Tests the builds of each score rule separately at each test landmark, pooled over heroes.
///
/// # Errors
/// Returns an error when the run, the analysis database, or a model fails.
pub fn compare_scoring_by_landmark(
    paths: &RunPaths,
    resources: ExtractionResources,
    rules: &[ItemScoring],
) -> Result<Vec<LandmarkAgreement>> {
    let study = RunStudy::load(paths, resources)?;
    let catalog = study.catalog();
    let test = study.test();
    let effects = study.development_effects()?;
    let hero_ids = test
        .iter()
        .map(|state| state.hero_id)
        .collect::<BTreeSet<_>>();
    let mut results = Vec::new();
    for scoring in rules {
        let builds = hero_ids
            .iter()
            .filter_map(|hero_id| {
                assemble_build_with_scoring(
                    *hero_id,
                    effects,
                    catalog,
                    study.development_medians(),
                    *scoring,
                )
                .map(|build| (*hero_id, build.phase_sets))
            })
            .collect::<Vec<_>>();
        for landmark_s in EVALUATION_LANDMARKS {
            let groups = builds
                .iter()
                .map(|(hero_id, phase_sets)| {
                    let states = test
                        .iter()
                        .copied()
                        .filter(|state| state.hero_id == *hero_id && state.landmark_s == landmark_s)
                        .collect::<Vec<_>>();
                    (states, phase_sets.clone())
                })
                .collect::<Vec<_>>();
            results.push(LandmarkAgreement {
                scoring: *scoring,
                landmark_s,
                evaluation: evaluate_pooled_builds(&groups, catalog)?,
            });
        }
    }
    Ok(results)
}

/// The pooled held-out test of builds from the earliest part of the development matches.
#[derive(Debug)]
pub struct FractionResult {
    pub fraction: f64,
    pub matches: usize,
    pub evaluation: BuildEvaluation,
}

/// Tests builds that use only the earliest fraction of the development matches.
///
/// Match identifiers increase with time. Each fraction keeps the development matches with the
/// smallest identifiers. All fractions use the same test matches and the installed score rule.
///
/// # Errors
/// Returns an error when a fraction is outside (0, 1], or when the run or a model fails.
pub fn compare_training_fractions(
    paths: &RunPaths,
    resources: ExtractionResources,
    fractions: &[f64],
) -> Result<Vec<FractionResult>> {
    let study = RunStudy::load(paths, resources)?;
    let catalog = study.catalog();
    let (test, development) = study.folds();
    let sample = crate::run_inputs::ResearchSample::open(paths, resources, &development)?;
    let matches = &sample.matches;
    let mut test_by_hero = BTreeMap::<u64, Vec<&LandmarkState>>::new();
    for state in &test {
        test_by_hero.entry(state.hero_id).or_default().push(state);
    }
    let mut results = Vec::new();
    for fraction in fractions {
        if !(*fraction > 0.0 && *fraction <= 1.0) {
            return Err(deadlock_data::Error::new("Each fraction must be in (0, 1]"));
        }
        let target = count_as_f64(u64::try_from(matches.len())?)? * fraction;
        let mut kept = matches.len();
        for count in 1..=matches.len() {
            if count_as_f64(u64::try_from(count)?)? >= target {
                kept = count;
                break;
            }
        }
        let ids = matches.iter().take(kept).copied().collect::<BTreeSet<_>>();
        let subset = development
            .iter()
            .copied()
            .filter(|state| ids.contains(&state.match_id))
            .collect::<Vec<_>>();
        let (sample_catalog, medians) = sample.inputs(&subset, catalog)?;
        let catalog = &sample_catalog;
        eprintln!("Testing fraction {fraction} with {kept} matches");
        let effects = estimate_item_effects(&subset, catalog, &PHASES)?;
        let builds = test_by_hero
            .iter()
            .filter_map(|(hero_id, states)| {
                assemble_build(*hero_id, &effects, catalog, &medians)
                    .map(|build| (states.clone(), build.phase_sets))
            })
            .collect::<Vec<_>>();
        results.push(FractionResult {
            fraction: *fraction,
            matches: kept,
            evaluation: evaluate_pooled_builds(&builds, catalog)?,
        });
    }
    Ok(results)
}

/// Tests whether owning the situational items predicts the match result beyond CORE agreement.
///
/// The builds come from development matches. For each test state, the base value is the CORE
/// agreement, and the alternative value is the share of the hero's situational items that the
/// player owns.
///
/// # Errors
/// Returns an error when the run, the analysis database, or a model fails.
pub fn compare_situational_signal(
    paths: &RunPaths,
    resources: ExtractionResources,
) -> Result<AgreementPair> {
    let study = RunStudy::load(paths, resources)?;
    let catalog = study.catalog();
    let test = study.test();
    let effects = study.development_effects()?;
    let hero_ids = test
        .iter()
        .map(|state| state.hero_id)
        .collect::<BTreeSet<_>>();
    let mut samples = Vec::new();
    let mut heroes = 0;
    for hero_id in hero_ids {
        let Some(build) = assemble_build(hero_id, effects, catalog, study.development_medians())
        else {
            continue;
        };
        let situational = build
            .situational
            .iter()
            .map(|item| item.item_id)
            .collect::<BTreeSet<_>>();
        if situational.is_empty() {
            continue;
        }
        heroes += 1;
        let total = count_as_f64(u64::try_from(situational.len())?)?;
        for state in test
            .iter()
            .copied()
            .filter(|state| state.hero_id == hero_id)
        {
            let Some(core) = measure_agreement(state, &build.phase_sets, catalog) else {
                continue;
            };
            let owned = state
                .item_ids
                .iter()
                .filter(|item| situational.contains(item))
                .count();
            samples.push((state, core, count_as_f64(u64::try_from(owned)?)? / total));
        }
    }
    fit_agreement_pair(&samples, heroes)
}

/// The CORE overlap of one hero's builds from two disjoint halves of the development matches.
#[derive(Debug)]
pub struct BuildStability {
    pub hero_id: u64,
    pub core_overlap: f64,
    pub same_key_item: bool,
}

/// Compares builds from the earlier and the later half of the development matches.
///
/// The halves split the development matches in chronological order. The overlap is the
/// Jaccard index of the two CORE item sets. In cumulative mode, the second build uses all
/// development matches, as a later sync of the same patch does.
///
/// # Errors
/// Returns an error when the run, the analysis database, or a model fails.
pub fn measure_build_stability(
    paths: &RunPaths,
    resources: ExtractionResources,
    scoring: ItemScoring,
    cumulative: bool,
) -> Result<Vec<BuildStability>> {
    let study = RunStudy::load(paths, resources)?;
    let catalog = study.catalog();
    let development = study.development();
    let sample = crate::run_inputs::ResearchSample::open(paths, resources, &development)?;
    let matches = &sample.matches;
    let ids = matches
        .iter()
        .take(matches.len() / 2)
        .copied()
        .collect::<BTreeSet<_>>();
    let (earlier, later): (Vec<_>, Vec<_>) = development
        .iter()
        .copied()
        .partition(|state| ids.contains(&state.match_id));
    let later = if cumulative { &development } else { &later };
    let (first_catalog, first_medians) = sample.inputs(&earlier, catalog)?;
    let (second_catalog, second_medians) = sample.inputs(later, catalog)?;
    let earlier_effects = estimate_item_effects(&earlier, &first_catalog, &PHASES)?;
    let later_effects = estimate_item_effects(later, &second_catalog, &PHASES)?;
    let hero_ids = development
        .iter()
        .map(|state| state.hero_id)
        .collect::<BTreeSet<_>>();
    let mut results = Vec::new();
    for hero_id in hero_ids {
        let (Some(first), Some(second)) = (
            assemble_build_with_scoring(
                hero_id,
                &earlier_effects,
                &first_catalog,
                &first_medians,
                scoring,
            ),
            assemble_build_with_scoring(
                hero_id,
                &later_effects,
                &second_catalog,
                &second_medians,
                scoring,
            ),
        ) else {
            continue;
        };
        let items = |build: &crate::build_assembly::AssembledBuild| {
            build
                .core
                .iter()
                .map(|item| item.item_id)
                .collect::<BTreeSet<_>>()
        };
        let (first_items, second_items) = (items(&first), items(&second));
        let union = first_items.union(&second_items).count().max(1);
        let shared = first_items.intersection(&second_items).count();
        results.push(BuildStability {
            hero_id,
            core_overlap: count_as_f64(u64::try_from(shared)?)?
                / count_as_f64(u64::try_from(union)?)?,
            same_key_item: first.key_item_id == second.key_item_id,
        });
    }
    Ok(results)
}

/// Returns the z values of per-hero build tests after the agreements move at random.
///
/// For each hero and seed, the agreements move between test states of the same landmark in a
/// fixed pseudo-random order. With correct standard errors, the z values follow a standard
/// normal distribution. Builds use the installed score rule.
///
/// # Errors
/// Returns an error when the run, the analysis database, or a model fails.
pub fn measure_label_placebo(
    paths: &RunPaths,
    resources: ExtractionResources,
    seeds: &[u64],
) -> Result<Vec<f64>> {
    let study = RunStudy::load(paths, resources)?;
    let catalog = study.catalog();
    let test = study.test();
    let effects = study.development_effects()?;
    let hero_ids = test
        .iter()
        .map(|state| state.hero_id)
        .collect::<BTreeSet<_>>();
    let mut z_values = Vec::new();
    for hero_id in hero_ids {
        let Some(build) = assemble_build(hero_id, effects, catalog, study.development_medians())
        else {
            continue;
        };
        let samples = test
            .iter()
            .copied()
            .filter(|state| state.hero_id == hero_id)
            .filter_map(|state| {
                measure_agreement(state, &build.phase_sets, catalog).map(|value| (state, value))
            })
            .collect::<Vec<_>>();
        for seed in seeds {
            let mut moved = samples.clone();
            for landmark in EVALUATION_LANDMARKS {
                let indices = (0..samples.len())
                    .filter(|index| samples[*index].0.landmark_s == landmark)
                    .collect::<Vec<_>>();
                let mut order = indices.clone();
                order.sort_by_key(|index| mix(seed ^ samples[*index].0.match_id));
                for (target, source) in indices.iter().zip(&order) {
                    moved[*target].1 = samples[*source].1;
                }
            }
            let evaluation = evaluate_agreements(&moved)?;
            if evaluation.standard_error > 0.0 {
                z_values.push(evaluation.agreement_coefficient / evaluation.standard_error);
            }
        }
    }
    Ok(z_values)
}

/// Tests whether owning the key item predicts the match result beyond CORE agreement.
///
/// The builds come from development matches. The test uses states at 20 and 30 minutes, after
/// most players can afford a Tier 3 or Tier 4 item. The alternative value is 1 when the player
/// owns the key item.
///
/// # Errors
/// Returns an error when the run, the analysis database, or a model fails.
pub fn compare_key_item_signal(
    paths: &RunPaths,
    resources: ExtractionResources,
) -> Result<AgreementPair> {
    let study = RunStudy::load(paths, resources)?;
    let catalog = study.catalog();
    let test = study.test();
    let effects = study.development_effects()?;
    let hero_ids = test
        .iter()
        .map(|state| state.hero_id)
        .collect::<BTreeSet<_>>();
    let mut samples = Vec::new();
    let mut heroes = 0;
    for hero_id in hero_ids {
        let Some(build) = assemble_build(hero_id, effects, catalog, study.development_medians())
        else {
            continue;
        };
        heroes += 1;
        for state in test
            .iter()
            .copied()
            .filter(|state| state.hero_id == hero_id && state.landmark_s >= LATE_PHASES[0])
        {
            let Some(core) = measure_agreement(state, &build.phase_sets, catalog) else {
                continue;
            };
            let owns = if state.item_ids.contains(&build.key_item_id) {
                1.0
            } else {
                0.0
            };
            samples.push((state, core, owns));
        }
    }
    fit_agreement_pair(&samples, heroes)
}

/// The held-out contrast of one additional build with the main build of its hero.
///
/// The contrast is the log-odds change when the player owns all items that only the additional
/// build has, instead of all items that only the main build has. A positive contrast means that
/// the additional build wins more in similar states.
#[derive(Debug)]
pub struct VariantContrast {
    pub hero_id: u64,
    pub key_item_id: u64,
    /// The contrast on all test matches, on matches with an even identifier, and on matches with
    /// an odd identifier. A value is missing when its states are too few for a test.
    pub estimates: [Option<CoefficientEstimate>; 3],
    /// The z values of the contrast after the differences move at random within each landmark.
    pub placebo_z: Vec<f64>,
    pub observations: usize,
}

/// Tests each additional build against the main build of its hero on the held-out test fold.
///
/// The builds come from development matches, as in production. At each test state, the items of
/// the two phase sets are shared, main-only, or variant-only. The model uses the owned cost share
/// of each part. It has the shared share, the mean of the two other shares, and half their
/// difference, so the difference coefficient is the contrast. The standard errors treat each
/// match as one cluster. Each seed gives one placebo z value for each additional build.
///
/// # Errors
/// Returns an error when the run, the analysis database, or a model fails.
pub fn compare_variant_contrasts(
    paths: &RunPaths,
    resources: ExtractionResources,
    selection: VariantSelection,
    seeds: &[u64],
) -> Result<Vec<VariantContrast>> {
    let study = RunStudy::load(paths, resources)?;
    let catalog = study.catalog();
    let test = study.test();
    let context = crate::hero_assembly::AssemblyContext {
        effects: study.development_effects()?,
        development_effects: study.development_effects()?,
        catalog,
        medians: study.development_medians(),
        development_medians: study.development_medians(),
        selection,
    };
    let mut contrasts = Vec::new();
    for hero_id in study.test_hero_ids() {
        let states = study
            .states()
            .iter()
            .filter(|s| s.hero_id == hero_id)
            .collect::<Vec<_>>();
        let assembly = crate::hero_assembly::DevelopmentBuilds::select(hero_id, &states, &context)?;
        let Some(main) = assembly.main else {
            continue;
        };
        let variants = assembly.variants;
        for variant in variants {
            let hero_test = test
                .iter()
                .copied()
                .filter(|state| state.hero_id == hero_id)
                .collect::<Vec<_>>();
            let samples = measure_contrast_samples(
                &hero_test,
                &main.phase_sets,
                &variant.build.phase_sets,
                catalog,
            );
            let half = |parity: u64| {
                samples
                    .iter()
                    .filter(|(state, _)| state.match_id % 2 == parity)
                    .copied()
                    .collect::<Vec<_>>()
            };
            let placebo_z = seeds
                .iter()
                .map(|seed| move_contrasts(&samples, *seed))
                .filter_map(|moved| fit_contrast(&moved).transpose())
                .map(|contrast| contrast.map(|value| value.z()))
                .collect::<Result<Vec<_>>>()?;
            contrasts.push(VariantContrast {
                hero_id,
                key_item_id: variant.build.key_item_id,
                estimates: [
                    fit_contrast(&samples)?.as_ref().map(estimate_of),
                    fit_contrast(&half(0))?.as_ref().map(estimate_of),
                    fit_contrast(&half(1))?.as_ref().map(estimate_of),
                ],
                placebo_z,
                observations: samples.len(),
            });
        }
    }
    Ok(contrasts)
}

const fn estimate_of(contrast: &BuildContrast) -> CoefficientEstimate {
    CoefficientEstimate {
        coefficient: contrast.coefficient,
        standard_error: contrast.standard_error,
    }
}

/// Moves the differences between states of the same landmark in a fixed pseudo-random order.
fn move_contrasts<'a>(samples: &[ContrastSample<'a>], seed: u64) -> Vec<ContrastSample<'a>> {
    let mut moved = samples.to_vec();
    for landmark in EVALUATION_LANDMARKS {
        let indices = (0..samples.len())
            .filter(|index| samples[*index].0.landmark_s == landmark)
            .collect::<Vec<_>>();
        let mut order = indices.clone();
        order.sort_by_key(|index| {
            let state = samples[*index].0;
            mix(seed ^ state.match_id ^ (u64::from(state.player_slot) << 48))
        });
        for (target, source) in indices.iter().zip(&order) {
            moved[*target].1[2] = samples[*source].1[2];
        }
    }
    moved
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::build_evaluation::create_test_state;
    use std::path::PathBuf;

    #[test]
    fn reject_equivalent_scoring_rules_before_loading_the_run() -> Result<()> {
        let paths = RunPaths {
            run: PathBuf::new(),
            raw: PathBuf::new(),
            cache: PathBuf::new(),
        };
        let result = compare_scoring_pair(
            &paths,
            ExtractionResources::default(),
            "1".parse()?,
            "1.0:0".parse()?,
        );
        assert!(result.is_err_and(|error| error.to_string().contains("different scoring rules")));
        Ok(())
    }

    #[test]
    fn require_alternative_variation_beyond_the_base_and_controls() -> Result<()> {
        let mut states = (0..200).map(create_test_state).collect::<Vec<_>>();
        for state in &mut states {
            state.hero_id = 1 + state.match_id % 2;
            state.team_lead = f64::from(state.match_id % 4 < 2) / 600_001.0;
        }
        let samples = |alternative: fn(&LandmarkState, f64) -> f64| {
            states
                .iter()
                .map(|state| {
                    let base = f64::from(state.match_id < 100);
                    (state, base, alternative(state, base))
                })
                .collect::<Vec<_>>()
        };
        let identical = samples(|_, base| base);
        assert!(fit_agreement_pair(&identical, 2).is_err());
        let dependent = samples(|state, base| {
            let by_hero = 0.5_f64.mul_add(base, 0.25 * f64::from(state.hero_id == 2));
            state.team_lead.mul_add(100_000.0, by_hero)
        });
        assert!(fit_agreement_pair(&dependent, 2).is_err());
        let independent = samples(|state, _| f64::from(state.match_id % 8 < 4));
        assert!(fit_agreement_pair(&independent[..199], 2).is_err());
        assert_eq!(fit_agreement_pair(&independent, 2)?.observations, 200);
        Ok(())
    }
}
