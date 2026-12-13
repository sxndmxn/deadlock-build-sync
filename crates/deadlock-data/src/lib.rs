#![forbid(unsafe_code)]
#![deny(warnings)]

mod artifact;
mod error;
mod execution_trace;
mod json;
mod patch;
mod rank;
mod statistics;
mod time;
mod trace_summary;

pub use artifact::{atomic_write, atomic_write_json, home_directory, read_json, state_directory};
pub use error::{Error, Result};
pub use execution_trace::{TraceSession, trace_operation};
pub use json::{
    array, canonical_json, file_sha256, fingerprint, integer, object, sha256, text, validate_sha256,
};
pub use patch::{Patch, PatchPost};
pub use rank::{Rank, RankRange};
pub use statistics::{ObservationCounts, count_as_f64};
pub use time::{date_text, format_timestamp, parse_timestamp};
pub use trace_summary::render_trace_summary;
