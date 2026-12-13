use std::collections::BTreeMap;

use deadlock_data::{Error, Result};

const MAXIMUM_ITERATIONS: usize = 30;
const CONVERGENCE_STEP: f64 = 1e-7;

const MATRIX_BUDGET: usize = 512 * 1024 * 1024;
static ALLOCATED: std::sync::Mutex<usize> = std::sync::Mutex::new(0);
static AVAILABLE: std::sync::Condvar = std::sync::Condvar::new();

/// Reserve the Hessian and its Cholesky factor for the lifetime of a fit.
#[derive(Debug)]
pub struct MatrixReservation(usize);
impl MatrixReservation {
    pub fn acquire(width: usize) -> Result<Self> {
        let bytes = width
            .checked_mul(width)
            .and_then(|count| count.checked_mul(2 * size_of::<f64>()))
            .filter(|bytes| *bytes <= MATRIX_BUDGET)
            .ok_or_else(|| Error::new("Regression matrices exceed the 512 MiB limit"))?;
        let failure = |_| Error::new("Matrix allocation lock failed");
        let used = ALLOCATED.lock().map_err(failure)?;
        let mut used = AVAILABLE
            .wait_while(used, |used| *used > MATRIX_BUDGET - bytes)
            .map_err(failure)?;
        *used += bytes;
        drop(used);
        Ok(Self(bytes))
    }
}
impl Drop for MatrixReservation {
    fn drop(&mut self) {
        let mut used = ALLOCATED
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *used -= self.0;
        drop(used);
        AVAILABLE.notify_all();
    }
}

/// One observation with sparse feature values and a binary outcome.
#[derive(Clone, Debug)]
pub struct FeatureRow {
    pub features: Vec<(usize, f64)>,
    pub label: f64,
}

/// One fitted coefficient with its match-clustered standard error.
#[derive(Clone, Copy, Debug)]
pub struct CoefficientEstimate {
    pub coefficient: f64,
    pub standard_error: f64,
}

/// Coefficients and the penalized Hessian at the solution.
#[derive(Debug)]
pub struct RidgeFit {
    pub coefficients: Vec<f64>,
    hessian: Vec<f64>,
    _reservation: MatrixReservation,
}

impl RidgeFit {
    /// Returns the standard error of one coefficient when rows in the same cluster are dependent.
    ///
    /// Each cluster adds the square of its summed score, projected on one row of the inverse Hessian.
    /// The clusters must be independent of each other. A match is one cluster.
    ///
    /// # Errors
    /// Returns an error when the cluster count differs from the row count,
    /// or when the Hessian is not positive definite.
    pub fn clustered_standard_error(
        &self,
        index: usize,
        rows: &[&FeatureRow],
        clusters: &[u64],
    ) -> Result<f64> {
        Ok(self
            .match_influences(index, rows, clusters)?
            .values()
            .map(|sum| sum * sum)
            .sum::<f64>()
            .sqrt())
    }

    pub fn match_influences(
        &self,
        index: usize,
        rows: &[&FeatureRow],
        clusters: &[u64],
    ) -> Result<BTreeMap<u64, f64>> {
        if rows.len() != clusters.len() {
            return Err(Error::new("Each row requires one cluster"));
        }
        let width = self.coefficients.len();
        let mut unit = vec![0.0; width];
        unit[index] = 1.0;
        let projection = solve_cholesky(&self.hessian, width, &unit)?;
        let mut sums = BTreeMap::<u64, f64>::new();
        for (row, cluster) in rows.iter().zip(clusters) {
            let score = row
                .features
                .iter()
                .map(|(column, value)| self.coefficients[*column] * value)
                .sum::<f64>();
            let residual = row.label - logistic(score);
            *sums.entry(*cluster).or_default() += residual
                * row
                    .features
                    .iter()
                    .map(|(column, value)| projection[*column] * value)
                    .sum::<f64>();
        }
        Ok(sums)
    }
}

/// Fits a logistic regression with the penalty `0.5 * sum(penalty * (b - prior)^2)`.
///
/// The penalty pulls each coefficient toward its prior value. A larger penalty pulls harder.
///
/// # Errors
/// Returns an error for inconsistent dimensions, a feature index outside the width,
/// or a Hessian that is not positive definite.
pub fn fit_ridge_logistic(
    rows: &[&FeatureRow],
    prior: &[f64],
    penalty: &[f64],
) -> Result<RidgeFit> {
    let width = prior.len();
    if penalty.len() != width
        || width == 0
        || prior.iter().any(|v| !v.is_finite())
        || penalty
            .iter()
            .any(|value| !value.is_finite() || *value <= 0.0)
    {
        return Err(Error::new(
            "Ridge penalty requires one positive value for each coefficient",
        ));
    }
    if rows.iter().any(|row| !matches!(row.label, 0.0 | 1.0))
        || rows
            .iter()
            .flat_map(|row| &row.features)
            .any(|(index, value)| *index >= width || !value.is_finite())
    {
        return Err(Error::new("Feature index exceeds the coefficient count"));
    }
    let reservation = MatrixReservation::acquire(width)?;
    let mut coefficients = prior.to_vec();
    let mut hessian = vec![0.0; width * width];
    for _ in 0..MAXIMUM_ITERATIONS {
        let gradient = accumulate_derivatives(rows, &coefficients, prior, penalty, &mut hessian);
        let step = solve_cholesky(&hessian, width, &gradient)?;
        let largest = step
            .iter()
            .fold(0.0_f64, |largest, value| largest.max(value.abs()));
        if largest < CONVERGENCE_STEP {
            return Ok(RidgeFit {
                coefficients,
                hessian,
                _reservation: reservation,
            });
        }
        let loss = penalized_loss(rows, &coefficients, prior, penalty);
        let slope = gradient.iter().zip(&step).map(|(a, b)| a * b).sum::<f64>();
        let mut scale = 1.0_f64;
        let mut candidate = vec![0.0; width];
        loop {
            for ((value, old), change) in candidate.iter_mut().zip(&coefficients).zip(&step) {
                *value = (-scale).mul_add(*change, *old);
            }
            let next = penalized_loss(rows, &candidate, prior, penalty);
            if next.is_finite()
                && next
                    <= (8.0 * f64::EPSILON).mul_add(loss, (0.0001 * scale).mul_add(-slope, loss))
            {
                coefficients = candidate;
                break;
            }
            scale *= 0.5;
            if scale < 1e-10 {
                return Err(Error::new("Ridge line search failed to decrease loss"));
            }
        }
    }
    Err(Error::new("Ridge logistic regression did not converge"))
}

fn penalized_loss(
    rows: &[&FeatureRow],
    coefficients: &[f64],
    prior: &[f64],
    penalty: &[f64],
) -> f64 {
    let observations = rows.iter().map(|row| {
        let score = row
            .features
            .iter()
            .map(|(i, v)| coefficients[*i] * v)
            .sum::<f64>();
        let margin = if row.label > 0.5 { -score } else { score };
        margin.max(0.0) + (-margin.abs()).exp().ln_1p()
    });
    let penalties = coefficients
        .iter()
        .zip(prior)
        .zip(penalty)
        .map(|((b, p), k)| 0.5 * k * (b - p).powi(2));
    // Kahan summation preserves small changes in the total loss near the minimum.
    let mut total = 0.0;
    let mut correction = 0.0;
    for term in observations.chain(penalties) {
        let corrected = term - correction;
        let next = total + corrected;
        correction = (next - total) - corrected;
        total = next;
    }
    total
}

/// Returns the logistic probability for a linear score.
#[must_use]
pub fn logistic(score: f64) -> f64 {
    1.0 / (1.0 + (-score).exp())
}

fn accumulate_derivatives(
    rows: &[&FeatureRow],
    coefficients: &[f64],
    prior: &[f64],
    penalty: &[f64],
    hessian: &mut [f64],
) -> Vec<f64> {
    let width = coefficients.len();
    hessian.fill(0.0);
    let mut gradient = vec![0.0; width];
    for row in rows {
        let score = row
            .features
            .iter()
            .map(|(index, value)| coefficients[*index] * value)
            .sum::<f64>();
        let probability = logistic(score);
        let residual = probability - row.label;
        let weight = probability * (1.0 - probability);
        for (first, first_value) in &row.features {
            gradient[*first] += residual * first_value;
            for (second, second_value) in &row.features {
                hessian[first * width + second] += weight * first_value * second_value;
            }
        }
    }
    for index in 0..width {
        gradient[index] += penalty[index] * (coefficients[index] - prior[index]);
        hessian[index * width + index] += penalty[index];
    }
    gradient
}

fn solve_cholesky(matrix: &[f64], width: usize, right: &[f64]) -> Result<Vec<f64>> {
    let mut lower = vec![0.0; width * width];
    for row in 0..width {
        for column in 0..=row {
            let sum = (0..column)
                .map(|index| lower[row * width + index] * lower[column * width + index])
                .sum::<f64>();
            let value = matrix[row * width + column] - sum;
            if row == column {
                if value <= 0.0 || !value.is_finite() {
                    return Err(Error::new("Ridge Hessian is not positive definite"));
                }
                lower[row * width + column] = value.sqrt();
            } else {
                lower[row * width + column] = value / lower[column * width + column];
            }
        }
    }
    let mut forward = vec![0.0; width];
    for row in 0..width {
        let sum = (0..row)
            .map(|index| lower[row * width + index] * forward[index])
            .sum::<f64>();
        forward[row] = (right[row] - sum) / lower[row * width + row];
    }
    let mut solution = vec![0.0; width];
    for row in (0..width).rev() {
        let sum = (row + 1..width)
            .map(|index| lower[index * width + row] * solution[index])
            .sum::<f64>();
        solution[row] = (forward[row] - sum) / lower[row * width + row];
    }
    Ok(solution)
}

#[cfg(test)]
mod tests {
    use super::{FeatureRow, fit_ridge_logistic, logistic};
    use deadlock_data::Result;

    #[test]
    fn check_matrix_budget() {
        assert!(super::MatrixReservation::acquire(usize::MAX).is_err());
        assert!(super::MatrixReservation::acquire(5793).is_err());
    }

    #[test]
    fn fit_large_grouped_outcomes() -> Result<()> {
        let win = FeatureRow {
            features: vec![(0, 1.0)],
            label: 1.0,
        };
        let loss = FeatureRow {
            features: vec![(0, 1.0)],
            label: 0.0,
        };
        let mut rows = vec![&win; 49_152];
        rows.resize(65_536, &loss);

        let fit = fit_ridge_logistic(&rows, &[0.0], &[1.0])?;
        let intercept = fit.coefficients[0];
        // At the optimum, the predicted win rate plus the penalty term equals the observed rate.
        let rate = logistic(intercept) + intercept / 65_536.0;
        assert!((rate - 0.75).abs() < 2e-8);
        Ok(())
    }
}
