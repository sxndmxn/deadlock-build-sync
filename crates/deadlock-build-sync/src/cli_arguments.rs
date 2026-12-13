use std::path::PathBuf;

use clap::{Args, Parser, Subcommand, ValueEnum};
use deadlock_analysis::ExtractionResources;
use deadlock_data::{Rank, RankRange};
use deadlock_guides::BuildRules;
use deadlock_input::DEFAULT_API_BASE_URL;

#[derive(Clone, Copy, Debug, Eq, PartialEq, ValueEnum)]
pub enum TraceMode {
    Stages,
    Calls,
}

#[derive(Debug, Parser)]
#[command(
    name = "deadlock-build-sync",
    version,
    about = "Generate and install private Deadlock hero builds."
)]
pub struct Cli {
    /// Write an execution trace: workflow stages or instrumented calls.
    #[arg(long, global = true, value_enum, env = "DEADLOCK_BUILD_SYNC_TRACE")]
    pub trace: Option<TraceMode>,
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Generate a build for every hero and install the builds in Steam.
    Sync(SyncArguments),
    /// Generate a build for every hero without Steam changes.
    Build(BuildArguments),
    /// Install the generated builds without new analysis.
    Install(InstallArguments),
    /// Recover any interrupted artifact publication and check the builds without changing Steam.
    Status(StatusArguments),
    /// Restore the last successful installation backup or a specific backup.
    Restore(RestoreArguments),
    /// Display an execution trace summary.
    TraceSummary(TraceSummaryArguments),
}

impl Command {
    #[must_use]
    pub const fn name(&self) -> &'static str {
        match self {
            Self::Sync(_) => "sync",
            Self::Build(_) => "build",
            Self::Install(_) => "install",
            Self::Status(_) => "status",
            Self::Restore(_) => "restore",
            Self::TraceSummary(_) => "trace-summary",
        }
    }
}

#[derive(Debug, Args)]
pub struct LocationArguments {
    /// Steam account ID of the cache. Required when more than one account has a cache.
    #[arg(long, value_parser = clap::value_parser!(u32).range(1..))]
    pub account_id: Option<u32>,
    /// Path of the Steam hero build cache file. The default is a search of the Steam directories.
    #[arg(long)]
    pub cache_path: Option<PathBuf>,
}

#[derive(Debug, Args)]
pub struct BuildArguments {
    /// Base URL of the Deadlock API.
    #[arg(long, default_value = DEFAULT_API_BASE_URL)]
    pub api_base_url: String,

    /// Directory for hero-builds.json and the Markdown builds.
    #[arg(long)]
    pub artifacts: Option<PathBuf>,
    /// Lowest average match rank, for example ritualist-i.
    #[arg(long, default_value_t = RankRange::default().minimum)]
    pub min_rank: Rank,
    /// Highest average match rank, for example eternus-v.
    #[arg(long, default_value_t = RankRange::default().maximum)]
    pub max_rank: Rank,
    /// Name of the analysis run. Use with --resume to reuse its extracted matches.
    #[arg(long)]
    pub run_id: Option<String>,
    /// Reuse the extracted matches of --run-id.
    #[arg(long, requires = "run_id")]
    pub resume: bool,
    /// First match start time (ISO 8601). The default is the current patch.
    #[arg(long)]
    pub since: Option<String>,
    /// Last match end time (ISO 8601). The default is now.
    #[arg(long)]
    pub as_of: Option<String>,
    /// Extraction memory limit in decimal megabytes.
    #[arg(
        long,
        default_value_t = ExtractionResources::default().memory_limit_mb,
        value_parser = clap::value_parser!(u32).range(1..)
    )]
    pub extraction_memory_mb: u32,
    /// Database threads. The match download uses at least 64.
    #[arg(
        long,
        default_value_t = ExtractionResources::default().threads,
        value_parser = clap::value_parser!(u16).range(1..)
    )]
    pub extraction_threads: u16,
    /// Expensive CORE items that an additional build and each installed build must each have
    /// without the other. A smaller count accepts more similar additional builds.
    #[arg(
        long,
        default_value_t = BuildRules::default().variant_distinct_items,
        value_parser = clap::value_parser!(usize)
    )]
    pub variant_distinct_items: usize,
    /// Smallest cost share of the different expensive items between an additional build and
    /// each installed build, from 0 to 1.
    #[arg(long, default_value_t = BuildRules::default().variant_separation)]
    pub variant_separation: f64,
}

#[derive(Debug, Args)]
pub struct SyncArguments {
    #[command(flatten)]
    pub build: BuildArguments,
    #[command(flatten)]
    pub location: LocationArguments,
    /// Name at the start of each build title. The default is the local Steam name.
    #[arg(long)]
    pub persona: Option<String>,
}

#[derive(Debug, Args)]
pub struct InstallArguments {
    /// Base URL of the Deadlock API.
    #[arg(long, default_value = DEFAULT_API_BASE_URL)]
    pub api_base_url: String,

    #[command(flatten)]
    pub location: LocationArguments,
    /// Directory for hero-builds.json and the Markdown builds.
    #[arg(long)]
    pub artifacts: Option<PathBuf>,
    /// Name at the start of each build title. The default is the local Steam name.
    #[arg(long)]
    pub persona: Option<String>,
}

#[derive(Debug, Args)]
pub struct StatusArguments {
    /// Base URL of the Deadlock API.
    #[arg(long, default_value = DEFAULT_API_BASE_URL)]
    pub api_base_url: String,

    #[command(flatten)]
    pub location: LocationArguments,
    /// Directory for hero-builds.json and the Markdown builds.
    #[arg(long)]
    pub artifacts: Option<PathBuf>,
    /// Print the report as JSON.
    #[arg(long)]
    pub json: bool,
}

#[derive(Debug, Args)]
pub struct RestoreArguments {
    #[command(flatten)]
    pub location: LocationArguments,
    /// Restore the latest successful installation backup. The current cache gets a backup first.
    #[arg(long, hide = true)]
    pub latest: bool,
    /// Restore a specific backup directory for this account.
    #[arg(long, conflicts_with = "latest")]
    pub backup_id: Option<String>,
}

#[derive(Debug, Args)]
pub struct TraceSummaryArguments {
    /// Trace directory or trace.jsonl file.
    pub path: PathBuf,
    /// Largest number of call tree lines to show.
    #[arg(long, default_value = "200", value_parser = clap::value_parser!(u32).range(1..))]
    pub max_nodes: u32,
}
