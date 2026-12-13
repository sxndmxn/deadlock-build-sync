use std::collections::{BTreeMap, BTreeSet};

use deadlock_data::Result;
use deadlock_guides::{BuildContrast, BuildEvaluation, Confidence, ContrastSupport, HeroEstimate};

use crate::build_assembly::PhaseSets;
use crate::item_effects::{ItemCatalog, LandmarkState, covariate_features};
use crate::landmarks::EVALUATION_LANDMARKS;
use crate::ridge_logistic::{FeatureRow, fit_ridge_logistic};

const AGREEMENT_COLUMN: usize = crate::item_effects::COVARIATES;
const WIDTH: usize = AGREEMENT_COLUMN + EVALUATION_LANDMARKS.len();
pub const MINIMUM_OBSERVATIONS: usize = 200;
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
    let references = rows.iter().map(|(row, _)| row).collect::<Vec<_>>();
    if rows.len() < MINIMUM_OBSERVATIONS
        || !has_independent_variation(&references, width, AGREEMENT_COLUMN)
    {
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
/// test has fewer than 200 states or 20 distinct matches per side, or the controls explain the difference.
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

fn count_match_support(samples: &[ContrastSample<'_>]) -> Result<Option<ContrastSupport>> {
    let mut differences = BTreeMap::<u64, (f64, usize)>::new();
    for (state, values) in samples {
        let (difference, states) = differences.entry(state.match_id).or_default();
        *states += 1;
        if *states > EVALUATION_LANDMARKS.len() {
            return Ok(None);
        }
        *difference += values[2];
    }
    // The sum and mean have the same sign. Ties support neither build.
    Ok(Some(ContrastSupport {
        main_matches: u64::try_from(differences.values().filter(|(v, _)| *v < -1e-12).count())?,
        variant_matches: u64::try_from(differences.values().filter(|(v, _)| *v > 1e-12).count())?,
    }))
}

/// Remove the intercept and the group indicators by centering each column within each group.
/// The final indicator identifies the most specific group (landmark, or build and landmark).
/// All columns from 1 through the target precede the indicators in each evaluation row.
fn center_column(rows: &[&FeatureRow], width: usize, target: usize, column: usize) -> Vec<f64> {
    let group = |row: &FeatureRow| {
        row.features
            .last()
            .filter(|(index, _)| *index > target)
            .map_or(0, |(index, _)| *index)
    };
    // Measure offsets from the first value to preserve small differences near a nonzero mean.
    let mut means = vec![(0.0, 0.0, 0.0); width];
    for row in rows {
        let value = row.features[column].1;
        let (origin, mean, count) = &mut means[group(row)];
        if *count == 0.0 {
            *origin = value;
        }
        *count += 1.0;
        *mean += (value - *origin - *mean) / *count;
    }
    rows.iter()
        .map(|row| {
            let (origin, mean, _) = means[group(row)];
            row.features[column].1 - origin - mean
        })
        .collect()
}

fn column_norm(column: &[f64]) -> f64 {
    column.iter().map(|value| value * value).sum::<f64>().sqrt()
}

/// Use two passes of modified Gram-Schmidt to remove the orthonormal controls.
fn remove_controls(column: &mut [f64], basis: &[Vec<f64>]) {
    for _ in 0..2 {
        for control in basis {
            let projection = column.iter().zip(control).map(|(x, y)| x * y).sum::<f64>();
            for (value, direction) in column.iter_mut().zip(control) {
                *value = direction.mul_add(-projection, *value);
            }
        }
    }
}

/// A known affine copy of an earlier control cannot add a direction to the model.
/// Compare the products and their rounding errors without division.
fn is_affine_copy(rows: &[&FeatureRow], column: usize) -> bool {
    let Some(first) = rows.first() else {
        return false;
    };
    let offset = |row: &FeatureRow, index: usize| row.features[index].1 - first.features[index].1;
    let Some(second) = rows.iter().find(|row| offset(row, column) != 0.0) else {
        return true;
    };
    let scale = offset(second, column);
    let product_parts = |left: f64, right: f64| {
        let rounded = left * right;
        (rounded, left.mul_add(right, -rounded))
    };
    (1..column).any(|previous| {
        let other_scale = offset(second, previous);
        other_scale != 0.0
            && rows.iter().all(|row| {
                product_parts(offset(row, column), other_scale)
                    == product_parts(offset(row, previous), scale)
            })
    })
}

/// Test the target before the ridge penalty can hide dependence on the controls.
/// Normalize each nonconstant column so the rank tolerance is independent of the units.
pub fn has_independent_variation(rows: &[&FeatureRow], width: usize, target: usize) -> bool {
    const RELATIVE_TOLERANCE: f64 = 1e-8;
    let mut basis = Vec::new();
    for index in 1..=target {
        let mut column = center_column(rows, width, target, index);
        let norm = column_norm(&column);
        if !norm.is_finite() {
            return false;
        }
        if norm == 0.0 {
            continue;
        }
        for value in &mut column {
            *value /= norm;
        }
        remove_controls(&mut column, &basis);
        let residual = column_norm(&column);
        if index == target {
            return residual > RELATIVE_TOLERANCE;
        }
        if residual <= RELATIVE_TOLERANCE {
            // A small residual can explain the entire target. Reject an uncertain control rank.
            if !is_affine_copy(rows, index) {
                return false;
            }
            continue;
        }
        for value in &mut column {
            *value /= residual;
        }
        basis.push(column);
    }
    false
}

/// Fits the contrast model, or returns nothing when the states are too few.
///
/// # Errors
/// Returns an error when the model cannot be fitted.
pub fn fit_contrast(samples: &[ContrastSample<'_>]) -> Result<Option<BuildContrast>> {
    let observations = u64::try_from(samples.len())?;
    let Some(support) = count_match_support(samples)? else {
        return Ok(None);
    };
    if !support.is_sufficient(observations) {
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
    if !has_independent_variation(&references, CONTRAST_WIDTH, CONTRAST_COLUMN) {
        return Ok(None);
    }
    let fit = fit_ridge_logistic(
        &references,
        &[0.0; CONTRAST_WIDTH],
        &[PENALTY; CONTRAST_WIDTH],
    )?;
    let coefficient = fit.coefficients[CONTRAST_COLUMN];
    let standard_error = fit.clustered_standard_error(CONTRAST_COLUMN, &references, &matches)?;
    if !coefficient.is_finite() || !standard_error.is_finite() || standard_error <= 0.0 {
        return Ok(None);
    }
    Ok(Some(BuildContrast {
        coefficient,
        standard_error,
        observations,
        support: Some(support),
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

#[cfg(test)]
pub fn create_test_state(id: u64) -> LandmarkState {
    LandmarkState {
        match_id: id,
        player_slot: 0,
        hero_id: 1,
        team_id: 0,
        fold: "test".into(),
        landmark_s: 1800,
        won: id % 100 < if id < 100 { 60 } else { 40 },
        average_badge: 80,
        net_worth: 36_000,
        owned_cost: 36_000,
        team_lead: 0.0,
        item_ids: vec![],
        enemy_item_ids: std::sync::Arc::default(),
        enemy_spirit_share: 0.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reject_comparisons_explained_by_team_lead_at_different_scales() -> Result<()> {
        let catalog = ItemCatalog::new(
            [1, 2]
                .map(|item_id| crate::item_effects::ItemAsset {
                    item_id,
                    item_name: item_id.to_string(),
                    class_name: item_id.to_string(),
                    tier: 3,
                    cost: 3200,
                    component_items_json: "[]".into(),
                    slot: "weapon".into(),
                    is_active: false,
                })
                .into(),
        )?;
        let main = PhaseSets::from([(1800, BTreeSet::from([1]))]);
        let variant = PhaseSets::from([(1800, BTreeSet::from([2]))]);
        for (baseline, lead) in [(0.0, 1.0 / 600_001.0), (0.0, 0.05), (0.1, 0.1 + 1e-12)] {
            let mut states = (0..200).map(create_test_state).collect::<Vec<_>>();
            for state in &mut states {
                let owns_variant = state.match_id >= 100;
                state.item_ids.push(if owns_variant { 2 } else { 1 });
                state.team_lead = if owns_variant { lead } else { baseline };
            }
            let compare = |states: &[LandmarkState]| {
                evaluate_contrast(
                    &states.iter().collect::<Vec<_>>(),
                    &main,
                    &variant,
                    &catalog,
                )
            };
            assert!(compare(&states)?.is_none());
            for state in &mut states {
                state.team_lead = if state.match_id % 2 == 0 {
                    lead
                } else {
                    baseline
                };
            }
            assert!(compare(&states)?.is_some_and(|contrast| contrast.is_worse()));
        }
        Ok(())
    }

    #[test]
    fn reject_an_uncertain_control_rank_but_allow_redundant_controls() -> Result<()> {
        let lower = 199_999.0 / 599_999.0;
        let upper = 200_000.0 / 600_002.0;
        let mut states = (0..200).map(create_test_state).collect::<Vec<_>>();
        for state in &mut states {
            state.average_badge = if state.match_id < 100 { 81 } else { 82 };
            state.team_lead = [-upper, -lower, lower, upper][usize::try_from(state.match_id / 50)?];
            state.won = state.match_id % 50 < if state.match_id % 100 < 50 { 30 } else { 20 };
        }
        let compare = |states: &[LandmarkState]| {
            let samples = states
                .iter()
                .map(|state| {
                    let difference = if state.match_id % 100 < 50 { -0.5 } else { 0.5 };
                    (state, [0.0, 0.5, difference])
                })
                .collect::<Vec<_>>();
            fit_contrast(&samples)
        };
        assert!(compare(&states)?.is_none());
        for state in &mut states {
            state.team_lead = if state.average_badge == 81 {
                -lower
            } else {
                lower
            };
        }
        assert!(compare(&states)?.is_some_and(|contrast| contrast.is_worse()));
        Ok(())
    }

    #[test]
    fn require_at_most_five_states_per_match_and_include_ties() -> Result<()> {
        let states = (0..41)
            .flat_map(|id| {
                EVALUATION_LANDMARKS.map(move |landmark| {
                    let mut state = create_test_state(id);
                    state.landmark_s = landmark;
                    state.won = id % 2 == 0;
                    state
                })
            })
            .collect::<Vec<_>>();
        let mut samples = states
            .iter()
            .map(|state| {
                let difference = match state.match_id {
                    0..20 => -0.5,
                    20..40 => 0.5,
                    _ => 0.0,
                };
                (state, [0.0, 0.5, difference])
            })
            .collect::<Vec<_>>();
        assert!(fit_contrast(&samples)?.is_some());
        samples.push(samples[0]);
        assert!(fit_contrast(&samples)?.is_none());
        Ok(())
    }

    #[test]
    fn distinguish_an_unavailable_agreement_from_a_fitted_zero() -> Result<()> {
        let mut catalog: deadlock_guides::HeroBuildCatalog =
            serde_json::from_str(include_str!("../../../tests/fixtures/imbue-catalog.json"))?;
        let mut states = (0..200).map(create_test_state).collect::<Vec<_>>();
        for state in &mut states {
            state.won = state.match_id % 2 == 0;
        }
        let variable = states
            .iter()
            .map(|state| (state, f64::from(state.match_id < 100)))
            .collect::<Vec<_>>();
        let constant = states.iter().map(|state| (state, 0.5)).collect::<Vec<_>>();
        for samples in [&variable[..199], &constant] {
            catalog.heroes[0].evaluation = evaluate_agreements(samples)?;
            let markdown = deadlock_guides::render_build_markdown(&catalog.heroes[0], &catalog)?;
            assert!(markdown.contains(&format!(
                "Agreement coefficient unavailable for {} held-out observations",
                samples.len()
            )));
            assert!(!markdown.contains("+0.00 ± 0.00"));
        }
        catalog.heroes[0].evaluation = evaluate_agreements(&variable)?;
        let markdown = deadlock_guides::render_build_markdown(&catalog.heroes[0], &catalog)?;
        assert!(markdown.contains("Agreement coefficient +0.00 ± "));
        assert!(catalog.heroes[0].evaluation.standard_error > 0.0);
        Ok(())
    }

    #[test]
    fn reject_unsupported_comparisons() -> Result<()> {
        let states = (0..200).map(create_test_state).collect::<Vec<_>>();
        for sign in [-1.0, 1.0] {
            let one_side = states
                .iter()
                .map(|state| {
                    let share = if state.match_id < 100 { 0.5 } else { 0.0 };
                    (state, [1.0, share, sign * share])
                })
                .collect::<Vec<_>>();
            assert!(fit_contrast(&one_side)?.is_none());
        }
        let constant = states.iter().map(|s| (s, 1.0)).collect::<Vec<_>>();
        assert_eq!(
            evaluate_agreements(&constant)?.confidence,
            Confidence::Limited
        );
        let collinear = states
            .iter()
            .map(|s| {
                let difference = if s.match_id % 2 == 0 { 0.5 } else { -0.5 };
                (s, [difference + 0.5, 0.5, difference])
            })
            .collect::<Vec<_>>();
        assert!(fit_contrast(&collinear)?.is_none());
        Ok(())
    }

    #[test]
    fn count_matches_once_and_require_two_hundred_states() -> Result<()> {
        let states = (0..200).map(create_test_state).collect::<Vec<_>>();
        for support in [19, 20] {
            let samples = states
                .iter()
                .map(|s| {
                    let difference = if s.match_id < support { -0.5 } else { 0.5 };
                    (s, [1.0, 0.5, difference])
                })
                .collect::<Vec<_>>();
            assert!(fit_contrast(&samples[..199])?.is_none());
            assert_eq!(fit_contrast(&samples)?.is_some(), support == 20);
            assert_eq!(
                count_match_support(&[samples.clone(), samples].concat())?
                    .is_some_and(|counts| counts.is_sufficient(400)),
                support == 20
            );
        }
        Ok(())
    }
}
