use std::collections::BTreeMap;

use deadlock_data::{
    Error, Patch, Result, array, atomic_write_json, fingerprint, integer, read_json,
    validate_sha256,
};
use deadlock_input::{SourceResponses, is_active_hero, parse_patch_feed, request_source_responses};
use serde_json::Value;

use crate::refresh_configuration::RunPaths;
use crate::run_manifest::SourceRecord;

pub const HEROES_FILE: &str = "heroes.json";
pub const ITEM_ASSETS_FILE: &str = "items-all.json";
pub const SHOP_ITEMS_FILE: &str = "items.json";
const PATCHES_FILE: &str = "patches.json";

/// The API responses that a run captures in its `raw` directory, in capture order.
pub const SOURCE_FILES: [&str; 5] = [
    "client_versions.json",
    HEROES_FILE,
    ITEM_ASSETS_FILE,
    SHOP_ITEMS_FILE,
    PATCHES_FILE,
];

pub fn read_snapshot_patch(paths: &RunPaths, as_of: i64) -> Result<Patch> {
    parse_patch_feed(&read_json(&paths.raw.join(PATCHES_FILE))?, Some(as_of))
}

pub fn validate_source_fingerprints(paths: &RunPaths, sources: &SourceRecord) -> Result<()> {
    let hashes = &sources.source_sha256;
    if hashes.len() != SOURCE_FILES.len() {
        return Err(Error::new(
            "Source snapshot requires all source fingerprints",
        ));
    }
    for name in SOURCE_FILES {
        let expected = hashes
            .get(name)
            .ok_or_else(|| Error::new(format!("Source snapshot has no fingerprint for {name}")))?;
        validate_sha256(expected, name)?;
        let document = read_json(&paths.raw.join(name))
            .map_err(|error| error.context(format!("Cannot validate source {name}")))?;
        if fingerprint(&document)? != *expected {
            return Err(Error::new(format!(
                "Source fingerprint differs for {name}. Use a new --run-id"
            )));
        }
    }
    Ok(())
}

pub fn capture_sources(paths: &RunPaths, base_url: &str) -> Result<SourceRecord> {
    let SourceResponses {
        client_version,
        client_versions,
        heroes,
        items,
        patches,
    } = request_source_responses(base_url)?;
    let heroes = select_asset_rows(&heroes, is_active_hero)?;
    let shop_items = select_asset_rows(&items, is_shop_item)?;
    let active_heroes = u64::try_from(heroes.len())?;
    let shop_item_count = u64::try_from(shop_items.len())?;
    let payloads = [
        client_versions,
        heroes.into(),
        items,
        shop_items.into(),
        patches,
    ];
    let mut source_sha256 = BTreeMap::new();
    for (name, payload) in SOURCE_FILES.into_iter().zip(payloads) {
        atomic_write_json(&paths.raw.join(name), &payload)?;
        source_sha256.insert(name.to_owned(), fingerprint(&payload)?);
    }
    Ok(SourceRecord {
        client_version,
        active_heroes,
        shop_items: shop_item_count,
        source_sha256,
    })
}

fn select_asset_rows(document: &Value, predicate: fn(&Value) -> bool) -> Result<Vec<Value>> {
    let rows = array(document)?;
    if rows.iter().any(|row| !row.is_object()) {
        return Err(Error::new("Asset response must contain only objects"));
    }
    let mut rows = rows
        .iter()
        .filter(|row| predicate(row))
        .cloned()
        .collect::<Vec<_>>();
    rows.sort_by_key(|row| row["id"].as_u64());
    for row in &rows {
        integer(row, "id")?;
    }
    Ok(rows)
}

fn is_shop_item(row: &Value) -> bool {
    row["id"].is_u64()
        && row["type"] == "upgrade"
        && row["shopable"] == true
        && !row["disabled"].as_bool().unwrap_or(false)
        && row["item_tier"]
            .as_u64()
            .is_some_and(|tier| (1..=4).contains(&tier))
}
