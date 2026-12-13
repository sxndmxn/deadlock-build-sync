use duckdb::Row;
use duckdb::arrow::array::UInt64Array;
use duckdb::types::{ListType, Value as SqlValue, ValueRef};
use serde::Deserialize;

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::sync::Arc;

use deadlock_data::{Error, RankRange, Result};

use crate::build_assembly::{PurchaseMedian, PurchaseMedians};
use crate::database::{AnalysisDatabase, Parameters, convert_database_error};
use crate::item_effects::{ItemCatalog, LandmarkState};
use crate::landmarks::EVALUATION_LANDMARKS;
use crate::refresh_configuration::{ExtractionResources, RunPaths};
use crate::run_manifest::RunManifest;
use crate::sources::{HEROES_FILE, SHOP_ITEMS_FILE};
use crate::sql_resources::sql;

#[derive(Debug, Deserialize)]
struct PurchaseMedianRow {
    hero_id: u64,
    item_id: u64,
    median_buy_time_s: f64,
    median_net_worth: u32,
    lower_quartile_net_worth: u32,
    upper_quartile_net_worth: u32,
}

/// Landmark states, shop items, and purchase medians for build assembly.
#[derive(Debug)]
pub struct AssemblyInputs {
    pub states: Vec<LandmarkState>,
    pub catalog: ItemCatalog,
    pub medians: PurchaseMedians,
    pub development_medians: PurchaseMedians,
}

/// Opens the run database with the rank parameters of the run cohort.
pub fn open_run_database(
    paths: &RunPaths,
    resources: ExtractionResources,
    ranks: RankRange,
) -> Result<(AnalysisDatabase, Parameters)> {
    let database = AnalysisDatabase::open_read_only(
        &paths.database(),
        &paths.raw.join("duckdb-read-tmp"),
        resources,
    )?;
    let parameters = Parameters::from([
        (
            "minimum_badge".into(),
            SqlValue::UInt(u32::from(ranks.minimum.badge())),
        ),
        (
            "maximum_badge".into(),
            SqlValue::UInt(u32::from(ranks.maximum.badge())),
        ),
    ]);
    Ok((database, parameters))
}

pub fn load_assembly_inputs(
    database: &AnalysisDatabase,
    parameters: &Parameters,
    paths: &RunPaths,
) -> Result<AssemblyInputs> {
    eprintln!("Loading landmark states");
    let mut snapshot_parameters = parameters.clone();
    snapshot_parameters.insert(
        "landmark_seconds".into(),
        SqlValue::Text(serde_json::to_string(&EVALUATION_LANDMARKS)?),
    );
    let states = load_landmark_states(database, &snapshot_parameters)?;
    let landmarks = states
        .iter()
        .map(|state| state.landmark_s)
        .collect::<BTreeSet<_>>();
    if let Some(missing) = EVALUATION_LANDMARKS
        .iter()
        .find(|landmark| !landmarks.contains(landmark))
    {
        return Err(Error::new(format!(
            "The extracted landmark states have no rows at {missing} s. The run has too few matches, or select_landmark_states.sql dropped a landmark"
        )));
    }
    let mut catalog = ItemCatalog::new(
        database.query_rows(sql!("builds/select_item_assets"), &Parameters::new())?,
    )?;
    let assets = deadlock_data::read_json(&paths.raw.join(SHOP_ITEMS_FILE))?;
    let active = deadlock_data::array(&assets)?
        .iter()
        .filter(|item| item["is_active_item"] == true || item["activation"] == "active")
        .map(|item| deadlock_data::integer(item, "id"))
        .collect::<Result<BTreeSet<_>>>()?;
    for asset in &mut catalog.items {
        asset.is_active = active.contains(&asset.item_id);
    }
    let mut inputs = crate::api_inputs::ApiInputs::read(
        &paths.raw.join(crate::api_inputs::DEVELOPMENT_INPUTS_FILE),
    )?;
    let all_assets = deadlock_data::read_json(&paths.raw.join(crate::sources::ITEM_ASSETS_FILE))?;
    inputs.validate_orders(deadlock_data::array(&all_assets)?);
    let imbues = crate::item_imbues::read_imbues(database, parameters, true)?;
    catalog.progression = crate::inventory_effects::read_progressions(
        &deadlock_data::read_json(&paths.raw.join(HEROES_FILE))?,
        &inputs,
        &imbues,
    )?;
    Ok(AssemblyInputs {
        states,
        catalog,
        medians: load_purchase_medians(database, parameters, false)?,
        development_medians: load_purchase_medians(database, parameters, true)?,
    })
}

fn load_purchase_medians(
    database: &AnalysisDatabase,
    parameters: &Parameters,
    development_only: bool,
) -> Result<PurchaseMedians> {
    let mut parameters = parameters.clone();
    parameters.insert(
        "development_only".into(),
        SqlValue::UTinyInt(u8::from(development_only)),
    );
    Ok(database
        .query_rows::<PurchaseMedianRow>(sql!("builds/select_item_purchase_medians"), &parameters)?
        .into_iter()
        .map(|row| {
            (
                (row.hero_id, row.item_id),
                PurchaseMedian {
                    buy_time_s: row.median_buy_time_s,
                    net_worth: row.median_net_worth,
                    soul_window: [row.lower_quartile_net_worth, row.upper_quartile_net_worth],
                },
            )
        })
        .collect())
}

fn load_landmark_states(
    database: &AnalysisDatabase,
    parameters: &Parameters,
) -> Result<Vec<LandmarkState>> {
    let mut inventories = HashSet::new();
    database.query_mapped_rows(sql!("builds/select_landmark_states"), parameters, |row| {
        read_landmark_state(row, &mut inventories)
    })
}

fn read_landmark_state(
    row: &Row<'_>,
    inventories: &mut HashSet<Arc<[u64]>>,
) -> Result<LandmarkState> {
    let read_items = |index| -> Result<Vec<u64>> {
        let items = match row
            .get_ref(index)
            .map_err(|error| convert_database_error(&error))?
        {
            ValueRef::List(ListType::Regular(list), index) => list.value(index),
            ValueRef::List(ListType::Large(list), index) => list.value(index),
            _ => return Err(Error::new("Landmark item IDs must be a list")),
        };
        let item_ids = items
            .as_any()
            .downcast_ref::<UInt64Array>()
            .and_then(|ids| ids.iter().collect::<Option<Vec<_>>>())
            .ok_or_else(|| Error::new("Landmark item IDs must be unsigned 64-bit integers"))?;
        Ok(item_ids)
    };
    let item_ids = read_items(10)?;
    let enemy = read_items(13)?;
    let enemy_item_ids = inventories
        .get(enemy.as_slice())
        .cloned()
        .unwrap_or_else(|| {
            let ids = Arc::from(enemy);
            inventories.insert(Arc::clone(&ids));
            ids
        });
    let state = || -> duckdb::Result<LandmarkState> {
        Ok(LandmarkState {
            match_id: row.get(0)?,
            player_slot: row.get(1)?,
            team_id: row.get(2)?,
            hero_id: row.get(3)?,
            fold: row.get(4)?,
            landmark_s: row.get(5)?,
            won: row.get(6)?,
            average_badge: row.get(7)?,
            net_worth: row.get(8)?,
            team_lead: row.get(9)?,
            item_ids,
            enemy_item_ids,
            enemy_spirit_share: row.get(11)?,
            owned_cost: row.get(12)?,
        })
    };
    state().map_err(|error| convert_database_error(&error))
}

#[derive(Debug, Deserialize)]
struct TeamHeroRow {
    match_id: u64,
    team_id: i32,
    hero_ids: Vec<u64>,
}

/// The heroes of each team of each match, by match identifier and team identifier.
pub type TeamHeroes = BTreeMap<(u64, i32), Vec<u64>>;

/// Loads the heroes of each team in the extracted matches of a run.
///
/// The query reads all players of each match, also calibration players and players outside
/// the rank range, because the enemy team includes them.
///
/// # Errors
/// Returns an error when the manifest, the analysis database, or the query fails.
pub fn load_team_heroes(paths: &RunPaths, resources: ExtractionResources) -> Result<TeamHeroes> {
    let ranks = RunManifest::read(paths)?.cohort.ranks()?;
    let (database, _) = open_run_database(paths, resources, ranks)?;
    Ok(database
        .query_rows::<TeamHeroRow>(sql!("builds/select_team_heroes"), &Parameters::new())?
        .into_iter()
        .map(|row| ((row.match_id, row.team_id), row.hero_ids))
        .collect())
}

/// Loads the assembly inputs of a run with the rank range of its manifest.
///
/// # Errors
/// Returns an error when the manifest, the analysis database, or a query fails.
pub fn load_run_inputs(paths: &RunPaths, resources: ExtractionResources) -> Result<AssemblyInputs> {
    let ranks = RunManifest::read(paths)?.cohort.ranks()?;
    let (database, parameters) = open_run_database(paths, resources, ranks)?;
    load_assembly_inputs(&database, &parameters, paths)
}

/// A separate read connection keeps the sample filter local to one experiment.
pub struct ResearchSample {
    database: AnalysisDatabase,
    parameters: Parameters,
    heroes: serde_json::Value,
    pub matches: Vec<u64>,
}

impl ResearchSample {
    #[cfg(test)]
    pub const fn from_database(
        database: AnalysisDatabase,
        parameters: Parameters,
        heroes: serde_json::Value,
    ) -> Self {
        Self {
            database,
            parameters,
            heroes,
            matches: Vec::new(),
        }
    }

    pub fn open(
        paths: &RunPaths,
        resources: ExtractionResources,
        development: &[&LandmarkState],
    ) -> Result<Self> {
        let ranks = RunManifest::read(paths)?.cohort.ranks()?;
        let (database, parameters) = open_run_database(paths, resources, ranks)?;
        let available = development
            .iter()
            .map(|s| s.match_id)
            .collect::<BTreeSet<_>>();
        let query = "SELECT match_id FROM player_matches
            GROUP BY match_id ORDER BY min(start_time), match_id";
        let matches = database
            .query_mapped_rows(query, &Parameters::new(), |row| {
                row.get(0).map_err(|error| convert_database_error(&error))
            })?
            .into_iter()
            .filter(|id| available.contains(id))
            .collect();
        let heroes = deadlock_data::read_json(&paths.raw.join(HEROES_FILE))?;
        eprintln!(
            "The research samples omit API upgrade times. The API cannot isolate these matches."
        );
        Ok(Self {
            database,
            parameters,
            heroes,
            matches,
        })
    }

    pub fn inputs(
        &self,
        states: &[&LandmarkState],
        catalog: &ItemCatalog,
    ) -> Result<(ItemCatalog, PurchaseMedians)> {
        let matches = states.iter().map(|s| s.match_id).collect::<BTreeSet<_>>();
        let query = "CREATE OR REPLACE TEMP TABLE match_folds AS
            SELECT unnest(cast($ids AS UBIGINT[])) AS match_id, 'development' AS fold";
        let ids = SqlValue::Text(serde_json::to_string(&matches)?);
        self.database
            .execute(query, &Parameters::from([("ids".into(), ids)]))?;
        let medians = load_purchase_medians(&self.database, &self.parameters, true)?;
        let imbues = crate::item_imbues::read_imbues(&self.database, &self.parameters, true)?;
        let mut sample = ItemCatalog::new(catalog.items.clone())?;
        sample.progression = crate::inventory_effects::read_progressions(
            &self.heroes,
            &crate::api_inputs::ApiInputs::default(),
            &imbues,
        )?;
        Ok((sample, medians))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn include_calibration_inventory_and_isolate_research_purchases() -> Result<()> {
        let db = AnalysisDatabase::open(
            std::path::Path::new(":memory:"),
            ExtractionResources {
                memory_limit_mb: 128,
                threads: 1,
            },
        )?;
        let empty = Parameters::new();
        db.execute("CREATE TABLE player_matches AS SELECT 10 AS match_id, i AS player_slot,
            (i//6)::INTEGER AS team_id,i+1 AS hero_id,i=11 AS calibration,i<6 AS won,
            80 AS average_badge,2000 AS duration_s FROM range(12) AS t(i);
            CREATE TABLE match_folds AS SELECT m AS match_id,'development' AS fold FROM (VALUES (10),(1)) AS t(m);
            CREATE TABLE player_snapshots AS SELECT 10 AS match_id,i AS player_slot,900 AS stat_time,10000 AS net_worth FROM range(12) AS t(i);
            CREATE TABLE team_snapshots AS SELECT 10 AS match_id,i AS team_id,900 AS stat_time,60000 AS team_net_worth FROM range(2) AS t(i);
            CREATE TABLE item_assets AS SELECT 42 AS item_id,'spirit' AS slot,3000 AS cost;
            CREATE TABLE purchases AS SELECT m AS match_id,s AS player_slot,s+1 AS hero_id,s=11 AS calibration,1 AS item_purchase_ordinal,42 AS item_id,
            80 AS average_badge, 0 AS imbued_ability_id, n AS own_net_worth_at_buy, 500 AS buy_time,0 AS sold_time
            FROM (VALUES (10,11,9000),(10,0,5000),(1,0,15000)) AS t(m,s,n)",&empty)?;
        let mut parameters = Parameters::from([
            ("minimum_badge".into(), SqlValue::UInt(60)),
            ("maximum_badge".into(), SqlValue::UInt(110)),
        ]);
        parameters.insert("landmark_seconds".into(), SqlValue::Text("[900]".into()));
        let states = load_landmark_states(&db, &parameters)?;
        assert_eq!(states.len(), 11);
        assert_eq!(states[0].enemy_item_ids.as_ref(), [42]);
        assert!(Arc::ptr_eq(
            &states[0].enemy_item_ids,
            &states[1].enemy_item_ids
        ));
        assert_eq!(states[0].owned_cost, 3000);
        check_zero_and_missing_spirit_share(&db, &parameters)?;
        parameters.remove("landmark_seconds");
        let sample = ResearchSample::from_database(db, parameters, serde_json::json!([]));
        let catalog = ItemCatalog::new(Vec::new())?;
        let (_, medians) = sample.inputs(&[&states[0]], &catalog)?;
        assert_eq!(medians[&(1, 42)].net_worth, 5000);
        let mut later = states[0].clone();
        later.match_id = 1;
        let (_, medians) = sample.inputs(&[&later], &catalog)?;
        assert_eq!(medians[&(1, 42)].net_worth, 15000);
        Ok(())
    }

    fn check_zero_and_missing_spirit_share(
        database: &AnalysisDatabase,
        parameters: &Parameters,
    ) -> Result<()> {
        database.execute(
            "INSERT INTO item_assets VALUES (43, 'weapon', 2000);
            INSERT INTO purchases
            SELECT 1, i, i+1, false, 1, item, 80, 0, 5000, 500, 0
            FROM range(6,11) AS player(i) CROSS JOIN range(42,44) AS asset(item)",
            &Parameters::new(),
        )?;
        let states = load_landmark_states(database, parameters)?;
        // The sixth hero has no development purchases.
        assert!((states[0].enemy_spirit_share - 0.60).abs() < 1e-10);
        database.execute(
            "INSERT INTO purchases VALUES (1, 11, 12, false, 1, 43, 80, 0, 5000, 500, 0)",
            &Parameters::new(),
        )?;
        let states = load_landmark_states(database, parameters)?;
        assert!((states[0].enemy_spirit_share - 0.50).abs() < 1e-10);
        Ok(())
    }
}
