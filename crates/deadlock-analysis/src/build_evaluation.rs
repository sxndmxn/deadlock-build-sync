use std::collections::{BTreeMap, BTreeSet};

use deadlock_data::Result;
use deadlock_guides::{BuildContrast, BuildEvaluation, Confidence, HeroEstimate};

use crate::build_assembly::PhaseSets;
use crate::item_effects::{ItemCatalog, LandmarkState, covariate_features};
use crate::landmarks::EVALUATION_LANDMARKS;
use crate::ridge_logistic::{FeatureRow, fit_ridge_logistic};

const AGREEMENT_COLUMN: usize = crate::item_effects::COVARIATES;
const WIDTH: usize = AGREEMENT_COLUMN + EVALUATION_LANDMARKS.len();
const MINIMUM_OBSERVATIONS: usize = 200;
const PENALTY: f64 = 1.0;

/// Tests a build on held-out states of one hero.
///
/// Agreement is the cost share of the phase set that the player owns.
/// The model adjusts for relative net worth, team lead, rank, and landmark.
/// The agreement coefficient is the log-odds change from no agreement to full agreement.
/// The standard error treats each match as one cluster, because the landmarks of one player
/// share one match result.
///
/// # Errors
/// Returns an error when the model cannot be fitted.
pub fn evaluate_build(
    states: &[&LandmarkState],
    phase_sets: &PhaseSets,
    catalog: &ItemCatalog,
) -> Result<BuildEvaluation> {
    Ok(evaluate_build_with_matches(states, phase_sets, catalog)?.0)
}

pub type MatchInfluences = BTreeMap<u64, f64>;

pub fn evaluate_build_with_matches(
    states: &[&LandmarkState],
    phase_sets: &PhaseSets,
    catalog: &ItemCatalog,
) -> Result<(BuildEvaluation, MatchInfluences)> {
    let rows = states
        .iter()
        .filter_map(|state| {
            build_evaluation_row(state, phase_sets, catalog).map(|row| (row, state.match_id))
        })
        .collect::<Vec<_>>();
    fit_agreement(&rows, WIDTH)
}

/// Tests given agreements of held-out states of one hero, as `evaluate_build` does.
///
/// # Errors
/// Returns an error when the model cannot be fitted.
pub fn evaluate_agreements(samples: &[(&LandmarkState, f64)]) -> Result<BuildEvaluation> {
    let rows = samples
        .iter()
        .filter_map(|(state, agreement)| {
            agreement_row(state, *agreement).map(|row| (row, state.match_id))
        })
        .collect::<Vec<_>>();
    Ok(fit_agreement(&rows, WIDTH)?.0)
}

/// Tests several builds with one model, for example one build per hero.
///
/// Each state uses the phase sets of its own build. One indicator for each build and landmark
/// keeps differences between builds out of the agreement coefficient.
///
/// # Errors
/// Returns an error when the model cannot be fitted.
pub fn evaluate_pooled_builds(
    builds: &[(Vec<&LandmarkState>, PhaseSets)],
    catalog: &ItemCatalog,
) -> Result<BuildEvaluation> {
    let mut groups = BTreeMap::<(usize, u32), usize>::new();
    let mut rows = Vec::new();
    for (build_index, (states, phase_sets)) in builds.iter().enumerate() {
        for state in states {
            let Some(mut row) = build_evaluation_row(state, phase_sets, catalog) else {
                continue;
            };
            let next = groups.len();
            let group = *groups
                .entry((build_index, state.landmark_s))
                .or_insert(next);
            if group > 0 {
                row.features.push((WIDTH + group - 1, 1.0));
            }
            rows.push((row, state.match_id));
        }
    }
    Ok(fit_agreement(&rows, WIDTH + groups.len().saturating_sub(1))?.0)
}

fn fit_agreement(
    rows: &[(FeatureRow, u64)],
    width: usize,
) -> Result<(BuildEvaluation, MatchInfluences)> {
    if rows.len() < MINIMUM_OBSERVATIONS {
        return Ok((
            BuildEvaluation {
                agreement_coefficient: 0.0,
                standard_error: 0.0,
                observations: u64::try_from(rows.len())?,
                confidence: Confidence::Limited,
                hero_estimate: None,
            },
            MatchInfluences::new(),
        ));
    }
    let references = rows.iter().map(|(row, _)| row).collect::<Vec<_>>();
    let matches = rows
        .iter()
        .map(|(_, match_id)| *match_id)
        .collect::<Vec<_>>();
    let fit = fit_ridge_logistic(&references, &vec![0.0; width], &vec![PENALTY; width])?;
    let coefficient = fit.coefficients[AGREEMENT_COLUMN];
    let influences = fit.match_influences(AGREEMENT_COLUMN, &references, &matches)?;
    let standard_error = influences.values().map(|s| s * s).sum::<f64>().sqrt();
    Ok((
        BuildEvaluation {
            agreement_coefficient: coefficient,
            standard_error,
            observations: u64::try_from(rows.len())?,
            confidence: Confidence::classify(coefficient, standard_error),
            hero_estimate: None,
        },
        influences,
    ))
}

/// Returns the cost share of the build's latest phase set that the player owns at the state.
///
/// The value is missing outside the test landmarks or before the first phase set.
#[must_use]
pub fn measure_agreement(
    state: &LandmarkState,
    phase_sets: &PhaseSets,
    catalog: &ItemCatalog,
) -> Option<f64> {
    if !EVALUATION_LANDMARKS.contains(&state.landmark_s) {
        return None;
    }
    let (_, target) = phase_sets.range(..=state.landmark_s).next_back()?;
    let target_cost = catalog.cost(target);
    if target_cost == 0 {
        return None;
    }
    let owned = state.item_ids.iter().copied().collect::<BTreeSet<_>>();
    Some(
        f64::from(catalog.cost(&target.intersection(&owned).copied().collect()))
            / f64::from(target_cost),
    )
}

fn build_evaluation_row(
    state: &LandmarkState,
    phase_sets: &PhaseSets,
    catalog: &ItemCatalog,
) -> Option<FeatureRow> {
    agreement_row(state, measure_agreement(state, phase_sets, catalog)?)
}

fn agreement_row(state: &LandmarkState, agreement: f64) -> Option<FeatureRow> {
    let position = EVALUATION_LANDMARKS
        .iter()
        .position(|landmark| *landmark == state.landmark_s)?;
    let mut features = covariate_features(state).to_vec();
    features.push((AGREEMENT_COLUMN, agreement));
    if position > 0 {
        features.push((AGREEMENT_COLUMN + position, 1.0));
    }
    Some(FeatureRow {
        features,
        label: if state.won { 1.0 } else { 0.0 },
    })
}

/// One test state with the owned cost share of the shared items, the mean of the main-only and
/// variant-only shares, and half of the variant-only share minus the main-only share.
pub type ContrastSample<'a> = (&'a LandmarkState, [f64; 3]);

const CONTRAST_COLUMN: usize = AGREEMENT_COLUMN + 2;
const CONTRAST_WIDTH: usize = CONTRAST_COLUMN + EVALUATION_LANDMARKS.len();

/// Tests an additional build against the main build of its hero on held-out states (E39, E41).
///
/// At each test state, the items of the two latest phase sets are shared, main-only, or
/// variant-only. The model uses the owned cost share of each part with the covariates and the
/// landmark terms of the build test. The coefficient of half the difference is the contrast:
/// the log-odds change when the player owns the variant-only items instead of the main-only
/// items. The standard error treats each match as one cluster. The result is missing when the
/// test has fewer than 200 states.
///
/// # Errors
/// Returns an error when the model cannot be fitted.
pub fn evaluate_contrast(
    states: &[&LandmarkState],
    main: &PhaseSets,
    variant: &PhaseSets,
    catalog: &ItemCatalog,
) -> Result<Option<BuildContrast>> {
    fit_contrast(&measure_contrast_samples(states, main, variant, catalog))
}

/// Returns the contrast values of each state at a test landmark where both builds have own items.
#[must_use]
pub fn measure_contrast_samples<'a>(
    states: &[&'a LandmarkState],
    main: &PhaseSets,
    variant: &PhaseSets,
    catalog: &ItemCatalog,
) -> Vec<ContrastSample<'a>> {
    states
        .iter()
        .filter_map(|state| {
            measure_contrast(state, main, variant, catalog).map(|values| (*state, values))
        })
        .collect()
}

fn measure_contrast(
    state: &LandmarkState,
    main: &PhaseSets,
    variant: &PhaseSets,
    catalog: &ItemCatalog,
) -> Option<[f64; 3]> {
    if !EVALUATION_LANDMARKS.contains(&state.landmark_s) {
        return None;
    }
    let (_, main) = main.range(..=state.landmark_s).next_back()?;
    let (_, variant) = variant.range(..=state.landmark_s).next_back()?;
    let owned = state.item_ids.iter().copied().collect::<BTreeSet<_>>();
    let share = |items: BTreeSet<u64>| {
        let cost = catalog.cost(&items);
        (cost > 0).then(|| {
            f64::from(catalog.cost(&items.intersection(&owned).copied().collect()))
                / f64::from(cost)
        })
    };
    let main_only = share(main.difference(variant).copied().collect())?;
    let variant_only = share(variant.difference(main).copied().collect())?;
    let shared = share(main.intersection(variant).copied().collect()).unwrap_or(0.0);
    Some([
        shared,
        f64::midpoint(main_only, variant_only),
        (variant_only - main_only) / 2.0,
    ])
}

/// Fits the contrast model, or returns nothing when the states are too few.
///
/// # Errors
/// Returns an error when the model cannot be fitted.
pub fn fit_contrast(samples: &[ContrastSample<'_>]) -> Result<Option<BuildContrast>> {
    if samples.len() < MINIMUM_OBSERVATIONS {
        return Ok(None);
    }
    let rows = samples
        .iter()
        .map(|(state, [shared, mean, difference])| {
            let mut features = covariate_features(state).to_vec();
            features.extend([
                (AGREEMENT_COLUMN, *shared),
                (AGREEMENT_COLUMN + 1, *mean),
                (CONTRAST_COLUMN, *difference),
            ]);
            if let Some(position) = EVALUATION_LANDMARKS
                .iter()
                .position(|landmark| *landmark == state.landmark_s)
                .filter(|position| *position > 0)
            {
                features.push((CONTRAST_COLUMN + position, 1.0));
            }
            FeatureRow {
                features,
                label: if state.won { 1.0 } else { 0.0 },
            }
        })
        .collect::<Vec<_>>();
    let matches = samples
        .iter()
        .map(|(state, _)| state.match_id)
        .collect::<Vec<_>>();
    let references = rows.iter().collect::<Vec<_>>();
    let fit = fit_ridge_logistic(
        &references,
        &[0.0; CONTRAST_WIDTH],
        &[PENALTY; CONTRAST_WIDTH],
    )?;
    Ok(Some(BuildContrast {
        coefficient: fit.coefficients[CONTRAST_COLUMN],
        standard_error: fit.clustered_standard_error(CONTRAST_COLUMN, &references, &matches)?,
        observations: u64::try_from(samples.len())?,
    }))
}

/// Pulls the held-out coefficient of each tested build toward the mean of comparable builds.
///
/// Split-half tests showed that the differences between heroes are mostly noise (E17 in
/// `docs/research-log.md`). The pull depends on the variance between builds beyond the noise:
/// a build keeps more of its own result when that variance is large or its own error is small.
/// Untested builds and pools with fewer than three tested builds do not change.
pub fn shrink_evaluations(evaluations: &mut [(&mut BuildEvaluation, &MatchInfluences)]) {
    let tested = evaluations
        .iter()
        .filter(|(e, _)| e.standard_error > 0.0)
        .collect::<Vec<_>>();
    if tested.len() < 3 {
        return;
    }
    let count = f64::from(u32::try_from(tested.len()).unwrap_or(u32::MAX));
    let mean = tested
        .iter()
        .map(|(e, _)| e.agreement_coefficient)
        .sum::<f64>()
        / count;
    let spread = tested
        .iter()
        .map(|(e, _)| (e.agreement_coefficient - mean).powi(2))
        .sum::<f64>();
    let total_variance = tested
        .iter()
        .map(|(e, _)| e.standard_error.powi(2))
        .sum::<f64>();
    let mut sums = MatchInfluences::new();
    for (_, scores) in &tested {
        add_match_scores(&mut sums, scores, 1.0);
    }
    let sum_variance = |scores: &MatchInfluences| scores.values().map(|s| s * s).sum::<f64>();
    let noise = total_variance - sum_variance(&sums) / count;
    let between = ((spread - noise) / (count - 1.0)).max(0.0);
    let weight = |e: &BuildEvaluation| 1.0 / e.standard_error.mul_add(e.standard_error, between);
    let weight_sum = tested.iter().map(|(e, _)| weight(e)).sum::<f64>();
    let mut pooled = 0.0;
    let mut squared_weights = 0.0;
    sums.clear();
    for (e, scores) in tested {
        let fraction = weight(e) / weight_sum;
        pooled += fraction * e.agreement_coefficient;
        squared_weights += fraction.powi(2);
        add_match_scores(&mut sums, scores, fraction);
    }
    let pooled_variance = sum_variance(&sums);
    for (e, scores) in evaluations
        .iter_mut()
        .filter(|(e, _)| e.standard_error > 0.0)
    {
        let variance = e.standard_error.powi(2);
        let fraction = weight(e) / weight_sum;
        let pull = variance / (variance + between);
        let covariance = scores.iter().map(|(id, s)| sums[id] * s).sum::<f64>();
        let sampling = (2.0 * pull * (1.0 - pull)).mul_add(
            covariance,
            (1.0 - pull)
                .powi(2)
                .mul_add(variance, pull.powi(2) * pooled_variance),
        );
        let heterogeneity =
            pull.powi(2) * between * (2.0f64.mul_add(-fraction, 1.0) + squared_weights);
        e.hero_estimate = Some(HeroEstimate {
            agreement_coefficient: e.agreement_coefficient,
            standard_error: e.standard_error,
        });
        e.agreement_coefficient = (e.agreement_coefficient - pooled).mul_add(1.0 - pull, pooled);
        e.standard_error = (sampling + heterogeneity).max(0.0).sqrt();
        e.confidence = Confidence::classify(e.agreement_coefficient, e.standard_error);
    }
}

fn add_match_scores(total: &mut MatchInfluences, scores: &MatchInfluences, weight: f64) {
    for (id, score) in scores {
        *total.entry(*id).or_default() += weight * score;
    }
}
