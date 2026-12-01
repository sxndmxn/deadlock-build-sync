//! Tests each hero's main build on two halves of the held-out test matches.
//!
//! Usage: `cargo run --release --bin research -- measure_label_halves RUN_DIRECTORY`
//!
//! The output is tab-separated text with one line for each hero.

use deadlock_analysis::{ExtractionResources, RunPaths, measure_label_halves};
use deadlock_data::{Error, Result};

pub fn run(paths: &RunPaths, options: &[String]) -> Result<()> {
    if !options.is_empty() {
        return Err(Error::new("This experiment takes no options"));
    }
    let resources = ExtractionResources::default();
    println!(
        "hero_id\teven_coefficient\teven_standard_error\teven_label\todd_coefficient\todd_standard_error\todd_label"
    );
    for halves in measure_label_halves(paths, resources)? {
        println!(
            "{}\t{:.4}\t{:.4}\t{}\t{:.4}\t{:.4}\t{}",
            halves.hero_id,
            halves.even.agreement_coefficient,
            halves.even.standard_error,
            halves.even.confidence.label(),
            halves.odd.agreement_coefficient,
            halves.odd.standard_error,
            halves.odd.confidence.label()
        );
    }
    Ok(())
}
