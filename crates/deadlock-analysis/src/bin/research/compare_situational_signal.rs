//! Tests whether owning the situational items predicts the match result beyond CORE agreement.
//!
//! Usage: `cargo run --release --bin research -- compare_situational_signal RUN_DIRECTORY`
//!
//! The output is tab-separated text with one line for each coefficient.

use deadlock_analysis::{ExtractionResources, RunPaths, compare_situational_signal};
use deadlock_data::{Error, Result};

pub fn run(paths: &RunPaths, options: &[String]) -> Result<()> {
    if !options.is_empty() {
        return Err(Error::new("This experiment takes no options"));
    }
    let resources = ExtractionResources::default();
    let result = compare_situational_signal(paths, resources)?;
    println!("value\tcoefficient\tstandard_error\tz\theroes\tobservations");
    for (name, value) in [("core", result.base), ("situational", result.alternative)] {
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
