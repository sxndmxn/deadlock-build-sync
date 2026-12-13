#![forbid(unsafe_code)]
#![deny(warnings)]

mod api;
mod api_analytics;
mod api_assets;
mod api_options;
mod api_patch;
mod api_session;
mod api_sources;
mod http_client;

pub use api::DeadlockApi;
pub use api_assets::{is_active_hero, select_active_heroes};
pub use api_options::{ApiOptions, DEFAULT_API_BASE_URL};
pub use api_patch::parse_patch_feed;
pub use api_sources::{SourceResponses, request_source_responses};
