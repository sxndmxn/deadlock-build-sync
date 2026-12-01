use std::collections::BTreeMap;

use deadlock_data::{Error, Result};
use deadlock_guides::{HeroBuild, ItemStatistics};
use serde::Deserialize;

use crate::database::{AnalysisDatabase, Parameters};
use crate::sql_resources::sql;

#[derive(Debug, Deserialize)]
struct ItemStatisticsRow {
    hero_id: u64,
    item_id: Option<u64>,
    hero_matches: u64,
    buyer_matches: u64,
    buyer_wins: u64,
}

#[derive(Debug, Default)]
pub struct HeroItemStatistics {
    pub purchases: BTreeMap<(u64, u64), ItemStatistics>,
    pub hero_matches: BTreeMap<u64, u64>,
}

/// # Errors
/// Returns an error when the database query or a purchase count is invalid.
pub fn load_item_statistics(
    database: &AnalysisDatabase,
    parameters: &Parameters,
) -> Result<HeroItemStatistics> {
    let mut result = HeroItemStatistics::default();
    for row in database
        .query_rows::<ItemStatisticsRow>(sql!("builds/select_item_statistics"), parameters)?
    {
        result.hero_matches.insert(row.hero_id, row.hero_matches);
        if let Some(item_id) = row.item_id {
            let statistics = ItemStatistics {
                hero_matches: row.hero_matches,
                buyer_matches: row.buyer_matches,
                buyer_wins: row.buyer_wins,
            };
            statistics.validate()?;
            result.purchases.insert((row.hero_id, item_id), statistics);
        }
    }
    Ok(result)
}

/// # Errors
/// Returns an error when a hero-specific build lacks purchase records.
pub fn attach_item_statistics(
    build: &mut HeroBuild,
    statistics: &HeroItemStatistics,
) -> Result<()> {
    let hero_id = build.hero_id;
    let generic = build.generic;
    for item in build.items_mut() {
        let counts = match statistics.purchases.get(&(hero_id, item.item_id)) {
            Some(counts) => counts.clone(),
            None if generic => ItemStatistics {
                hero_matches: statistics.hero_matches.get(&hero_id).copied().unwrap_or(0),
                buyer_matches: 0,
                buyer_wins: 0,
            },
            None => {
                return Err(Error::new(format!(
                    "Missing purchase statistics for hero {hero_id} and item {}",
                    item.item_id
                )));
            }
        };
        item.statistics = Some(counts);
    }
    Ok(())
}
