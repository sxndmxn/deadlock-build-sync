use deadlock_data::{Result, TraceSession, render_trace_summary, state_directory, trace_operation};

use crate::cli_arguments::{Cli, Command, TraceMode};
use crate::cli_commands::{run_build, run_install, run_restore, run_status, run_sync};
use crate::cli_output::print_text;
use crate::cli_paths::absolute_path;

/// # Errors
/// Returns an error when command inputs, generation, validation, storage, or trace configuration fails.
pub fn run_cli(cli: &Cli) -> Result<u8> {
    let mut trace = cli
        .trace
        .map(|mode| {
            TraceSession::start(
                &state_directory()?.join("traces"),
                cli.command.name(),
                mode == TraceMode::Calls,
            )
        })
        .transpose()?;
    let result = trace_operation("cli.run_command", Some("command"), || dispatch(cli));
    if let Some(trace) = &mut trace {
        let code = result.as_ref().copied().unwrap_or(1);
        if let Err(error) = trace.finish(code) {
            eprintln!("Trace output failed: {error}");
        }
        eprintln!("Trace: {}", trace.directory().display());
    }
    result
}

fn dispatch(cli: &Cli) -> Result<u8> {
    match &cli.command {
        Command::Sync(arguments) => run_sync(arguments, &arguments.build.api_base_url),
        Command::Build(arguments) => run_build(arguments, &arguments.api_base_url),
        Command::Install(arguments) => run_install(arguments, &arguments.api_base_url),
        Command::Status(arguments) => run_status(arguments, &arguments.api_base_url),
        Command::Restore(arguments) => run_restore(arguments),
        Command::TraceSummary(arguments) => {
            print_text(&render_trace_summary(
                &absolute_path(&arguments.path)?,
                arguments.max_nodes,
            )?)?;
            Ok(0)
        }
    }
}
