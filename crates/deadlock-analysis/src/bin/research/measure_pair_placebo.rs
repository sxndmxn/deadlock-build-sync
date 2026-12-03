//! Repeats the paired scale test after the alternative agreements move at random.
//!
//! Usage: `cargo run --release --bin research -- measure_pair_placebo RUN_DIRECTORY BASE_RULE ALTERNATIVE_RULE REPETITIONS`
//!
//! The output is tab-separated text with one z value for each repetition. With correct
//! standard errors, about 5% of the z values are beyond ±2.

use deadlock_analysis::{ExtractionResources, ItemScoring, RunPaths, measure_pair_placebo};
use deadlock_data::{Error, Result};

const USAGE: &str =
    "Usage: measure_pair_placebo RUN_DIRECTORY BASE_RULE ALTERNATIVE_RULE REPETITIONS";

pub fn run(paths: &RunPaths, options: &[String]) -> Result<()> {
    let [base, alternative, repetitions] = options else {
        return Err(Error::new(USAGE));
    };
    let repetitions = repetitions.parse::<u64>().map_err(|_| Error::new(USAGE))?;
    let resources = ExtractionResources::default();
    let seeds = (1..=repetitions).collect::<Vec<_>>();
    println!("seed\tz");
    let z_values = measure_pair_placebo(
        paths,
        resources,
        base.parse::<ItemScoring>()?,
        alternative.parse::<ItemScoring>()?,
        &seeds,
    )?;
    for (seed, z) in seeds.iter().zip(z_values) {
        println!("{seed}\t{z:.3}");
    }
    Ok(())
}
