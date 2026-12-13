use std::collections::BTreeMap;

use deadlock_data::{
    Error, Patch, Result, array, atomic_write_json, fingerprint, integer, read_json,
    validate_sha256,
};
use deadlock_input::{
    SourceResponses, parse_patch_feed, request_source_responses, select_active_heroes,
};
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
    let heroes = select_active_heroes(&heroes)?
        .into_values()
        .cloned()
        .collect::<Vec<_>>();
    let shop_items = select_asset_rows(&items, is_shop_item)?;
    validate_shop(&shop_items)?;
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
    let mut previous = 0;
    for row in &rows {
        let id = integer(row, "id")?;
        if id == previous {
            return Err(Error::new(format!("Invalid or duplicate asset ID {id}")));
        }
        previous = id;
    }
    Ok(rows)
}

/// Returns true for an available upgrade in a shop tier.
#[must_use]
pub fn is_shop_item(row: &Value) -> bool {
    row["type"] == "upgrade"
        && row["shopable"] == true
        && !row["disabled"].as_bool().unwrap_or(false)
        && row["item_tier"]
            .as_u64()
            .is_some_and(|tier| (1..=4).contains(&tier))
}

pub fn validate_shop(rows: &[Value]) -> Result<()> {
    let mut ids = std::collections::BTreeSet::new();
    if rows.is_empty() || rows.len() > 1024 {
        return Err(Error::new("The shop requires 1 to 1024 items"));
    }
    let mut total = 0u32;
    for row in rows {
        let id = integer(row, "id")?;
        let cost = u32::try_from(integer(row, "cost")?)?;
        if id == 0 || !ids.insert(id) || cost == 0 || i32::try_from(cost).is_err() {
            return Err(Error::new(format!("Invalid or duplicate shop item {id}")));
        }
        total = total
            .checked_add(cost)
            .ok_or_else(|| Error::new("Shop costs exceed the inventory range"))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{select_asset_rows, validate_shop};
    use serde_json::json;
    #[test]
    fn reject_duplicate_and_invalid_prices() {
        let heroes = json!([{"id": 1}, {"id": 2}, {"id": 1}]);
        assert!(select_asset_rows(&heroes, |_| true).is_err());
        let item = json!({"id":1,"cost":3000});
        assert!(validate_shop(&[json!({"id":0,"cost":500})]).is_err());
        assert!(validate_shop(&[json!({"id":1})]).is_err());
        let large = (1..=1025)
            .map(|id| json!({"id": id,"cost":1}))
            .collect::<Vec<_>>();
        assert!(validate_shop(&large[..1024]).is_ok());
        assert!(validate_shop(&large).is_err());
        assert!(validate_shop(&[item.clone(), item]).is_err());
        for price in [
            json!(0),
            json!(null),
            json!("3000"),
            json!(-1),
            json!(3.5),
            json!(2_147_483_648_u64),
        ] {
            assert!(validate_shop(&[json!({"id":1,"cost":price})]).is_err());
        }
    }
}
