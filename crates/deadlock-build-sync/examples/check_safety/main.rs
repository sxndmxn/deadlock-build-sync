#![forbid(unsafe_code)]

use clap::Parser as _;
use deadlock_build_sync::{Cli, run_cli};
use deadlock_data::Error;

const REFERENCE_CLI: &str = "--reference-cli";

mod artifact_checks;
mod counter_checks;
mod focus_checks;
mod freshness_checks;
mod imbue_checks;
mod layout_checks;
mod reference_data;
mod resume_checks;
mod steam_checks;
mod variant_checks;

fn main() -> deadlock_data::Result<()> {
    if std::env::args_os()
        .nth(1)
        .is_some_and(|argument| argument == REFERENCE_CLI)
    {
        let cli = Cli::try_parse_from(std::env::args_os().skip(1))
            .map_err(|error| Error::new(error.to_string()))?;
        return run_cli(&cli).map(|_| ());
    }

    artifact_checks::check_artifact_recovery()?;
    resume_checks::check_resume_sources()?;
    freshness_checks::check_installation_freshness()?;
    imbue_checks::check_imbue_encoding()?;
    focus_checks::check_build_focus()?;
    layout_checks::check_compact_layout()?;
    steam_checks::check_steam_safety()?;
    variant_checks::check_build_variants()?;
    counter_checks::check_counter_panels()?;
    println!("Isolated safety checks passed. The checks did not use live Steam files.");
    Ok(())
}
