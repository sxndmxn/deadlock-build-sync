use std::collections::BTreeMap;

use deadlock_data::{Error, Result, array, integer};
use serde_json::Value;

use crate::api_session::{ApiSession, object_rows};

pub fn build_tags(session: &mut ApiSession) -> Result<Vec<Value>> {
    let parameters = session.asset_parameters()?;
    object_rows(
        session.get("/v1/assets/build-tags", parameters)?,
        "Build tag assets",
    )
}

/// Returns the heroes that a player can select in a normal match.
///
/// # Errors
/// Returns an error for malformed records, duplicate IDs or an empty selection.
pub fn select_active_heroes(document: &Value) -> Result<BTreeMap<u64, &Value>> {
    let mut heroes = BTreeMap::new();
    let mut ids = std::collections::BTreeSet::new();
    for row in array(document)? {
        let id = integer(row, "id")?;
        if id == 0 || !ids.insert(id) {
            return Err(Error::new("Hero IDs must be positive and unique"));
        }
        if !row["player_selectable"].is_boolean()
            || ["disabled", "in_development"]
                .iter()
                .any(|field| row.get(field).is_some_and(|value| !value.is_boolean()))
            || row
                .get("game_mode")
                .is_some_and(|value| value.as_str().is_none_or(|mode| mode.trim().is_empty()))
        {
            return Err(Error::new(format!(
                "Invalid selection fields for hero {id}"
            )));
        }
        if is_active_hero(row) {
            heroes.insert(id, row);
        }
    }
    if heroes.is_empty() {
        return Err(Error::new("Active hero list is empty"));
    }
    Ok(heroes)
}

/// Tests the selection fields of a validated hero.
#[must_use]
pub fn is_active_hero(row: &Value) -> bool {
    row["id"].is_u64()
        && row["player_selectable"] == true
        && row["disabled"] != true
        && row["in_development"] != true
        && row["game_mode"]
            .as_str()
            .unwrap_or("normal")
            .eq_ignore_ascii_case("normal")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn reject_malformed_heroes_before_selection() -> Result<()> {
        let active = json!({"id":1,"player_selectable":true});
        for malformed in [
            json!({"id":"2","player_selectable":true}),
            json!({"id":2,"player_selectable":"false"}),
            json!({"id":2}),
            json!({"id":2,"player_selectable":false,"disabled":1}),
            json!({"id":2,"player_selectable":true,"game_mode":42}),
            active.clone(),
        ] {
            assert!(select_active_heroes(&json!([active, malformed])).is_err());
        }
        let rows = json!([active, {"id":2,"player_selectable":false},
            {"id":3,"player_selectable":true,"in_development":true}]);
        assert_eq!(
            select_active_heroes(&rows)?.into_keys().collect::<Vec<_>>(),
            [1]
        );
        Ok(())
    }
}
