mod compare_effect_models;
mod compare_item_scoring;
mod compare_key_item_signal;
mod compare_scoring_by_landmark;
mod compare_scoring_pair;
mod compare_situational_signal;
mod compare_training_fractions;
mod compare_variant_agreement;
mod compare_variant_contrasts;
mod estimate_counter_interactions;
mod estimate_enemy_hero_counters;
mod estimate_enemy_item_counters;
mod explain_variant_candidates;
mod export_split_item_effects;
mod measure_build_stability;
mod measure_counter_placebo;
mod measure_counter_windows;
mod measure_label_halves;
mod measure_label_placebo;
mod measure_pair_placebo;

use deadlock_analysis::RunPaths;
use deadlock_data::{Error, Result};
use std::path::Path;

type Experiment = fn(&RunPaths, &[String]) -> Result<()>;

fn main() -> Result<()> {
    let arguments = std::env::args().skip(1).collect::<Vec<_>>();
    let experiments: [(&str, Experiment); 20] = [
        ("compare_effect_models", compare_effect_models::run),
        ("compare_item_scoring", compare_item_scoring::run),
        ("compare_key_item_signal", compare_key_item_signal::run),
        (
            "compare_scoring_by_landmark",
            compare_scoring_by_landmark::run,
        ),
        ("compare_scoring_pair", compare_scoring_pair::run),
        (
            "compare_situational_signal",
            compare_situational_signal::run,
        ),
        (
            "compare_training_fractions",
            compare_training_fractions::run,
        ),
        ("compare_variant_agreement", compare_variant_agreement::run),
        ("compare_variant_contrasts", compare_variant_contrasts::run),
        (
            "estimate_counter_interactions",
            estimate_counter_interactions::run,
        ),
        (
            "estimate_enemy_hero_counters",
            estimate_enemy_hero_counters::run,
        ),
        (
            "estimate_enemy_item_counters",
            estimate_enemy_item_counters::run,
        ),
        (
            "explain_variant_candidates",
            explain_variant_candidates::run,
        ),
        ("export_split_item_effects", export_split_item_effects::run),
        ("measure_build_stability", measure_build_stability::run),
        ("measure_counter_placebo", measure_counter_placebo::run),
        ("measure_counter_windows", measure_counter_windows::run),
        ("measure_label_halves", measure_label_halves::run),
        ("measure_label_placebo", measure_label_placebo::run),
        ("measure_pair_placebo", measure_pair_placebo::run),
    ];
    let usage = || {
        format!(
            "Usage: research EXPERIMENT RUN_DIRECTORY [OPTIONS]\n{}",
            experiments
                .iter()
                .map(|(name, _)| *name)
                .collect::<Vec<_>>()
                .join("\n")
        )
    };
    if arguments == ["--help"] {
        println!("{}", usage());
        return Ok(());
    }
    let [name, directory, options @ ..] = arguments.as_slice() else {
        return Err(Error::new(usage()));
    };
    let (_, experiment) = experiments
        .iter()
        .find(|(command, _)| *command == name)
        .ok_or_else(|| Error::new(usage()))?;
    let path = Path::new(directory);
    let lock = std::fs::File::open(path.join(".refresh.lock"))?;
    lock.try_lock_shared()
        .map_err(|error| Error::new(format!("Cannot lock this run for research. {error}")))?;
    let paths = RunPaths::open(path)?;
    if !deadlock_analysis::RunManifest::read(&paths)?.completed {
        return Err(Error::new("Research requires a complete analysis run"));
    }
    experiment(&paths, options)
}
