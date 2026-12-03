use duckdb::Row;
use duckdb::arrow::array::UInt64Array;
use duckdb::types::{ListType, Value as SqlValue, ValueRef};
use serde::Deserialize;

use std::collections::{BTreeMap, BTreeSet};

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
    let states = database.query_mapped_rows(
        sql!("builds/select_landmark_states"),
        &snapshot_parameters,
        read_landmark_state,
    )?;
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
    let inputs = crate::api_inputs::ApiInputs::read(
        &paths.raw.join(crate::api_inputs::DEVELOPMENT_INPUTS_FILE),
    )?;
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

fn read_landmark_state(row: &Row<'_>) -> Result<LandmarkState> {
    let items = match row
        .get_ref(10)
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
