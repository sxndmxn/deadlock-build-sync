//! Repeats the counter test after the team conditions are moved to other teams at random.
//!
//! Usage: `cargo run --release --bin research -- measure_counter_placebo RUN_DIRECTORY REPETITIONS`
//!
//! The output is tab-separated text with one line for each z value. With correct standard
//! errors, about 5% of the z values are beyond ±2.

use deadlock_analysis::{ExtractionResources, RunPaths, measure_counter_placebo};
use deadlock_data::{Error, Result};

const USAGE: &str = "Usage: measure_counter_placebo RUN_DIRECTORY REPETITIONS";

pub fn run(paths: &RunPaths, options: &[String]) -> Result<()> {
    let [repetitions] = options else {
        return Err(Error::new(USAGE));
    };
    let repetitions = repetitions.parse::<u64>().map_err(|_| Error::new(USAGE))?;
    let seeds = (1..=repetitions).collect::<Vec<_>>();
    let resources = ExtractionResources::default();
    println!("seed\tphase_s\tterm\tz");
    for result in measure_counter_placebo(paths, resources, &seeds)? {
        for (term, z) in result.z_values.iter().enumerate() {
            println!("{}\t{}\t{term}\t{z:.3}", result.seed, result.phase_s);
        }
    }
    Ok(())
}
