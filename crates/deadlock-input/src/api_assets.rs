use deadlock_data::Result;
use serde_json::Value;

use crate::api_session::{ApiSession, object_rows};

pub fn build_tags(session: &mut ApiSession) -> Result<Vec<Value>> {
    let parameters = session.asset_parameters()?;
    object_rows(
        session.get("/v1/assets/build-tags", parameters)?,
        "Build tag assets",
    )
}

/// An active hero is one that a player can select in a normal match. Production builds one
/// build for every hero that passes this test.
#[must_use]
pub fn is_active_hero(row: &Value) -> bool {
    row["id"].is_u64()
        && row["player_selectable"].as_bool().unwrap_or(false)
        && !row["disabled"].as_bool().unwrap_or(false)
        && !row["in_development"].as_bool().unwrap_or(false)
        && row["game_mode"]
            .as_str()
            .unwrap_or("normal")
            .eq_ignore_ascii_case("normal")
}
