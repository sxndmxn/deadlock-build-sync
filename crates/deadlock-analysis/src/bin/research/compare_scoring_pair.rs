//! Tests whether builds of one effect scale add held-out signal beyond builds of another scale.
//!
//! Usage: `cargo run --release --bin research -- compare_scoring_pair RUN_DIRECTORY BASE_RULE ALTERNATIVE_RULE`
//!
//! The output is tab-separated text with one line for each agreement coefficient.
//! A positive alternative coefficient means that the alternative builds add signal.

use deadlock_analysis::{ExtractionResources, ItemScoring, RunPaths, compare_scoring_pair};
use deadlock_data::{Error, Result};

const USAGE: &str = "Usage: compare_scoring_pair RUN_DIRECTORY BASE_RULE ALTERNATIVE_RULE";

pub fn run(paths: &RunPaths, options: &[String]) -> Result<()> {
    let [base, alternative] = options else {
        return Err(Error::new(USAGE));
    };
    let scale = |text: &str| text.parse::<ItemScoring>();
    let resources = ExtractionResources::default();
    let result = compare_scoring_pair(paths, resources, scale(base)?, scale(alternative)?)?;
    println!("agreement\tcoefficient\tstandard_error\tz\theroes\tobservations");
    for (name, value) in [(base, result.base), (alternative, result.alternative)] {
        println!(
            "{name}\t{:.4}\t{:.4}\t{:.1}\t{}\t{}",
            value.coefficient,
            value.standard_error,
            value.coefficient / value.standard_error,
            result.heroes,
            result.observations
        );
    }
    Ok(())
}
