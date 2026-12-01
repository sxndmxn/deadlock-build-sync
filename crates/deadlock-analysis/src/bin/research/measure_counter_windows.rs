//! Measures the counter item groups in time windows of one extracted run.
//!
//! Usage: `cargo run --release --bin research -- measure_counter_windows RUN_DIRECTORY WINDOWS`
//!
//! The output is tab-separated text with one line for each window, group, and phase.
//! A positive coefficient means that the group wins more against its damage type.

use deadlock_analysis::{ExtractionResources, RunPaths, measure_counter_windows};
use deadlock_data::{Error, Result};

const USAGE: &str = "Usage: measure_counter_windows RUN_DIRECTORY WINDOWS [hero-terms]";

pub fn run(paths: &RunPaths, options: &[String]) -> Result<()> {
    let (windows, hero_terms) = match options {
        [windows] => (windows, false),
        [windows, option] if option == "hero-terms" => (windows, true),
        _ => return Err(Error::new(USAGE)),
    };
    let windows = windows.parse::<usize>().map_err(|_| Error::new(USAGE))?;
    let resources = ExtractionResources::default();
    println!("window\tmatches\ttarget\tphase_s\tcoefficient\tstandard_error\tobservations");
    for window in measure_counter_windows(paths, resources, windows, hero_terms)? {
        for evidence in &window.evidence {
            for phase in &evidence.phases {
                println!(
                    "{}\t{}\t{}\t{}\t{:.4}\t{:.4}\t{}",
                    window.window,
                    window.matches,
                    evidence.target.label(),
                    phase.phase_s,
                    phase.coefficient,
                    phase.standard_error,
                    phase.observations
                );
            }
        }
    }
    Ok(())
}
