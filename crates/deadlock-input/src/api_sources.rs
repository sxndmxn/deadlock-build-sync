use std::collections::BTreeMap;
use std::time::Duration;

use deadlock_data::{Error, Result, array};
use serde_json::Value;

use crate::api_options::REQUEST_INTERVAL;
use crate::api_patch::PATCH_FEED_PATH;
use crate::api_session::CLIENT_VERSIONS_PATH;
use crate::http_client::JsonHttpClient;

/// The API responses for a new analysis run.
#[derive(Debug)]
pub struct SourceResponses {
    pub client_version: u64,
    pub client_versions: Value,
    pub heroes: Value,
    pub items: Value,
    pub ranks: Value,
    pub patches: Value,
    pub openapi: Value,
}

/// Requests the source data and uses one client version for all versioned assets.
///
/// # Errors
/// Returns an error when a request fails or the API returns no numeric client version.
pub fn request_source_responses(base_url: &str) -> Result<SourceResponses> {
    let client = JsonHttpClient::new(base_url, Duration::from_secs(120), 5)?;
    client.set_request_interval(REQUEST_INTERVAL)?;
    let client_versions = client.get_json(CLIENT_VERSIONS_PATH, &BTreeMap::new())?;
    let client_version = array(&client_versions)?
        .iter()
        .filter_map(Value::as_u64)
        .max()
        .ok_or_else(|| Error::new("Client version response has no numeric version"))?;
    let parameters = BTreeMap::from([("client_version".into(), client_version.into())]);
    let mut hero_parameters = parameters.clone();
    hero_parameters.insert("only_active".into(), true.into());

    Ok(SourceResponses {
        client_version,
        client_versions,
        heroes: client.get_json("/v1/assets/heroes", &hero_parameters)?,
        items: client.get_json("/v1/assets/items", &parameters)?,
        ranks: client.get_json("/v1/assets/ranks", &parameters)?,
        patches: client.get_json(PATCH_FEED_PATH, &BTreeMap::new())?,
        openapi: client.get_json("/openapi.json", &BTreeMap::new())?,
    })
}
