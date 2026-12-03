//! Tests builds that use only the earliest fraction of the development matches.
//!
//! Usage: `cargo run --release --bin research -- compare_training_fractions RUN_DIRECTORY FRACTION...`
//!
//! The output is tab-separated text with one line for each fraction.

use deadlock_analysis::{ExtractionResources, RunPaths, compare_training_fractions};
use deadlock_data::{Error, Result};

const USAGE: &str = "Usage: compare_training_fractions RUN_DIRECTORY FRACTION...";

pub fn run(paths: &RunPaths, options: &[String]) -> Result<()> {
    let fractions = options;
    let fractions = fractions
        .iter()
        .map(|value| value.parse::<f64>().map_err(|_| Error::new(USAGE)))
        .collect::<Result<Vec<_>>>()?;
    let resources = ExtractionResources::default();
    println!("fraction\tdevelopment_matches\tagreement_coefficient\tstandard_error\tobservations");
    for result in compare_training_fractions(paths, resources, &fractions)? {
        println!(
            "{}\t{}\t{:.4}\t{:.4}\t{}",
            result.fraction,
            result.matches,
            result.evaluation.agreement_coefficient,
            result.evaluation.standard_error,
            result.evaluation.observations
        );
    }
    Ok(())
}
