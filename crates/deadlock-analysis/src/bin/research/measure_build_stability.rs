//! Compares builds from the earlier and the later half of the development matches.
//!
//! Usage: `cargo run --release --bin research -- measure_build_stability RUN_DIRECTORY [SCALE[:FLOOR] [cumulative]]`
//!
//! The output is tab-separated text with one line for each hero.

use deadlock_analysis::{
    DEFAULT_SCORING, ExtractionResources, ItemScoring, RunPaths, measure_build_stability,
};
use deadlock_data::Result;

pub fn run(paths: &RunPaths, options: &[String]) -> Result<()> {
    let mut arguments = options.iter();
    let scoring = arguments
        .next()
        .map_or(Ok(DEFAULT_SCORING), |rule| rule.parse::<ItemScoring>())?;
    let resources = ExtractionResources::default();
    println!("hero_id\tcore_overlap\tsame_key_item");
    for result in measure_build_stability(
        paths,
        resources,
        scoring,
        arguments.next().map(String::as_str) == Some("cumulative"),
    )? {
        println!(
            "{}\t{:.3}\t{}",
            result.hero_id, result.core_overlap, result.same_key_item
        );
    }
    Ok(())
}
