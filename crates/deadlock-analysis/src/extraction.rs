use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};

use deadlock_data::{
    Error, Result, array, fingerprint, format_timestamp, read_json, trace_operation,
};
use duckdb::types::{TimeUnit, Value as SqlValue};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::database::{AnalysisDatabase, Parameters};
use crate::item_effects::TEST_FOLD;
use crate::refresh_configuration::{
    Cohort, DUCKLAKE_URL, ExtractionResources, GAME_MODE, MATCH_MODE, RunPaths,
};
use crate::run_manifest::ExtractionRecord;
use crate::sources::SHOP_ITEMS_FILE;
use crate::sql_resources::sql;

/// 64 threads read one day of remote rows 3.8 times faster than 8 threads, at equal bytes.
const REMOTE_READ_THREADS: u16 = 64;
/// The server sends one file at about 10 to 15 MB/s, so the download reads 16 files at a time.
const REMOTE_DOWNLOAD_CONNECTIONS: usize = 16;

#[derive(Debug, Deserialize)]
struct RemoteFile {
    data_file: String,
    visibility: String,
}

pub fn extract_cohort(
    paths: &RunPaths,
    cohort: &Cohort,
    resources: ExtractionResources,
) -> Result<ExtractionRecord> {
    trace_operation("analysis.extract_cohort", Some("extract_cohort"), || {
        cohort.validate()?;
        std::fs::create_dir_all(&paths.cache)?;
        let lock = std::fs::File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(paths.cache.join("extraction.lock"))?;
        lock.lock()?;
        let database = connect_database(paths, resources)?;
        load_item_assets(&database, paths)?;
        extract_source_players(&database, paths, cohort, resources)?;
        eprintln!("Preparing match tables");
        database.execute(
            sql!("extract/create_eligible_matches"),
            &Parameters::from([("as_of_epoch_s".into(), SqlValue::BigInt(cohort.as_of))]),
        )?;
        database.execute(sql!("extract/create_player_matches"), &Parameters::new())?;
        let query = "SELECT count(DISTINCT match_id) FROM source_players
            ANTI JOIN eligible_matches USING (match_id)";
        let rejected = database.count(query, &Parameters::new())?;
        eprintln!("Rejected matches: {rejected}");
        create_match_folds(&database, cohort)?;
        for query in [
            sql!("extract/create_player_snapshots"),
            sql!("extract/create_team_snapshots"),
            sql!("extract/create_purchases"),
        ] {
            database.execute(query, &Parameters::new())?;
        }
        let counts = collect_extraction_counts(&database)?;
        drop(database);
        drop(lock);
        let temporary = paths.raw.join("duckdb-tmp");
        if temporary.is_dir() {
            std::fs::remove_dir_all(temporary)?;
        }
        Ok(counts)
    })
}

fn connect_database(paths: &RunPaths, resources: ExtractionResources) -> Result<AnalysisDatabase> {
    let database = AnalysisDatabase::open(&paths.database(), resources)?;
    database.execute(
        sql!("extract/set_temp_directory"),
        &Parameters::from([(
            "directory".into(),
            paths
                .raw
                .join("duckdb-tmp")
                .to_string_lossy()
                .into_owned()
                .into(),
        )]),
    )?;
    database.execute(sql!("extract/load_extensions"), &Parameters::new())?;
    database.execute(sql!("extract/create_s3_secret"), &Parameters::new())?;
    database.execute(
        sql!("extract/create_ducklake_secret"),
        &Parameters::from([("metadata_path".into(), SqlValue::Text(DUCKLAKE_URL.into()))]),
    )?;
    database.execute(sql!("extract/attach_remote"), &Parameters::new())?;
    let version = database.count(sql!("extract/select_current_snapshot"), &Parameters::new())?;
    database.execute(sql!("extract/detach_remote"), &Parameters::new())?;
    let version = Parameters::from([("version".into(), SqlValue::UBigInt(version))]);
    database.execute(sql!("extract/attach_remote_snapshot"), &version)?;
    database.execute(sql!("extract/create_source_snapshot"), &version)?;
    Ok(database)
}

/// Copies the cohort rows from the remote lake once, keeping the newest
/// version of each player row. Later extraction steps read only this table.
///
/// The cache keeps the rows of each remote file, so a run downloads only new files.
/// Remote reads wait on HTTP requests, so this step uses more threads than local steps.
fn extract_source_players(
    database: &AnalysisDatabase,
    paths: &RunPaths,
    cohort: &Cohort,
    resources: ExtractionResources,
) -> Result<()> {
    eprintln!(
        "Downloading ranked matches from {} to {}",
        format_timestamp(cohort.since)?,
        format_timestamp(cohort.as_of)?
    );
    set_threads(database, resources.threads.max(REMOTE_READ_THREADS))?;
    attach_cache(database, &paths.cache, cohort)?;
    let version = database.count(sql!("extract/select_source_snapshot"), &Parameters::new())?;
    let metadata = database.execute(
        sql!("extract/create_remote_files"),
        &Parameters::from([("version".into(), SqlValue::UBigInt(version))]),
    );
    let read_all = metadata.is_err();
    if let Err(error) = metadata {
        eprintln!("Cannot verify the file list. Read the complete snapshot. {error}");
        let empty = "CREATE OR REPLACE TEMP TABLE remote_files (
            data_file VARCHAR, data_file_size_bytes UBIGINT, visibility VARCHAR)";
        database.execute(empty, &Parameters::new())?;
    }
    refresh_cache_visibility(database, version)?;
    let missing = database
        .query_rows::<RemoteFile>(sql!("extract/select_missing_files"), &Parameters::new())?;
    let files = database.count(
        sql!("extract/count_table_rows"),
        &Parameters::from([("table".into(), SqlValue::Text("remote_files".into()))]),
    )?;
    eprintln!(
        "Remote files: {} new, {} from the cache",
        missing.len(),
        files.saturating_sub(u64::try_from(missing.len())?)
    );
    let mut parameters = build_cohort_parameters(cohort);
    download_files(database, &missing, &parameters)?;
    parameters.insert("read_all".into(), SqlValue::Boolean(read_all));
    database.execute_remote(sql!("extract/create_catalog_players"), &parameters)?;
    database.execute(
        sql!("extract/create_source_players"),
        &Parameters::from([(
            "as_of".into(),
            SqlValue::Timestamp(TimeUnit::Second, cohort.as_of),
        )]),
    )?;
    set_threads(database, resources.threads)
}

fn refresh_cache_visibility(database: &AnalysisDatabase, version: u64) -> Result<()> {
    let parameters = Parameters::from([("version".into(), SqlValue::UBigInt(version))]);
    let verified = matches!(
        database.count(sql!("extract/verify_snapshot_history"), &parameters),
        Ok(1)
    );
    database.retry_transaction(|| {
        if !verified {
            eprintln!(
                "The snapshot history does not confirm the cached rows. Download the cohort again."
            );
            database.execute("DELETE FROM remote_cache.files", &Parameters::new())?;
        }
        database.execute(sql!("extract/delete_stale_cache_rows"), &Parameters::new())?;
        database.execute(
            "DELETE FROM remote_cache.snapshot_identity",
            &Parameters::new(),
        )
    })?;
    // A missing checkpoint forces a full download on the next run.
    let checkpoint = "INSERT INTO remote_cache.snapshot_identity
        SELECT snapshot_id, snapshot_time, schema_version
        FROM remote.snapshots() WHERE snapshot_id = $version";
    if let Err(error) = database.execute(checkpoint, &parameters) {
        eprintln!("Cannot record the cache snapshot. {error}");
    }
    Ok(())
}

/// Attaches the cache of remote rows and removes the caches of other cohorts.
///
/// The file name contains a fingerprint of the cohort filters and of the cache SQL,
/// so a change of either one starts a new cache.
fn attach_cache(database: &AnalysisDatabase, directory: &Path, cohort: &Cohort) -> Result<()> {
    let key = fingerprint(&json!({
        "catalog": DUCKLAKE_URL,
        "extraction": crate::run_manifest::EXTRACTION_SQL_SHA256,
        "filters": cohort.cache_filters()?,
        "sql": [sql!("extract/create_cache_tables"), sql!("extract/insert_cache_players")],
    }))?;
    let name = format!("remote-players-{key}.duckdb");
    std::fs::create_dir_all(directory)?;
    for entry in std::fs::read_dir(directory)? {
        let entry = entry?;
        let file = entry.file_name();
        let file = file.to_string_lossy();
        let stem = file.strip_suffix(".wal").unwrap_or(&file);
        if stem != name
            && stem
                .strip_prefix("remote-players-")
                .and_then(|s| s.strip_suffix(".duckdb"))
                .is_some_and(|hash| hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit()))
        {
            std::fs::remove_file(entry.path())?;
        }
    }
    database.execute(
        sql!("extract/attach_cache"),
        &Parameters::from([(
            "path".into(),
            SqlValue::Text(directory.join(name).to_string_lossy().into_owned()),
        )]),
    )?;
    database.execute(sql!("extract/create_cache_tables"), &Parameters::new())
}

/// Downloads the cohort rows of the files into the cache, on several connections at a time.
///
/// The largest files start first. Several large files at the same time can exceed the memory
/// limit, so a file that stops at the memory limit is tried again alone after the other files.
/// Each transaction records the file and its rows together. A failed transaction leaves the cache unchanged.
/// Another error stops all connections at their next file, and a second failure stops the run.
fn download_files(
    database: &AnalysisDatabase,
    files: &[RemoteFile],
    parameters: &Parameters,
) -> Result<()> {
    let connections = (0..REMOTE_DOWNLOAD_CONNECTIONS.min(files.len()))
        .map(|_| database.try_clone())
        .collect::<Result<Vec<_>>>()?;
    let next = AtomicUsize::new(0);
    let deferred = std::thread::scope(|scope| {
        let downloads = connections
            .into_iter()
            .map(|connection| {
                let next = &next;
                scope.spawn(move || download_next_files(&connection, files, parameters, next))
            })
            .collect::<Vec<_>>();
        let mut deferred = Vec::new();
        for download in downloads {
            deferred.extend(
                download
                    .join()
                    .map_err(|_| Error::new("A remote download thread stopped unexpectedly"))??,
            );
        }
        Ok::<_, Error>(deferred)
    })?;
    if !deferred.is_empty() {
        eprintln!(
            "Retrying {} remote files one at a time after the memory limit stopped them",
            deferred.len()
        );
    }
    for file in deferred {
        download_file(database, file, parameters)?;
    }
    Ok(())
}

/// Downloads files until none remain, and returns the files that stopped at the memory limit.
///
/// Another error stops the other connections at their next file.
fn download_next_files<'a>(
    connection: &AnalysisDatabase,
    files: &'a [RemoteFile],
    parameters: &Parameters,
    next: &AtomicUsize,
) -> Result<Vec<&'a RemoteFile>> {
    let mut deferred = Vec::new();
    while let Some(file) = files.get(next.fetch_add(1, Ordering::Relaxed)) {
        match download_file(connection, file, parameters) {
            Ok(()) => {}
            Err(error) if is_memory_error(&error) => deferred.push(file),
            Err(error) => {
                next.store(files.len(), Ordering::Relaxed);
                return Err(error);
            }
        }
    }
    Ok(deferred)
}

/// Returns true when the database stopped a statement at its memory limit.
fn is_memory_error(error: &Error) -> bool {
    error.to_string().contains("Out of Memory Error")
}

/// Copies the cohort rows of one file into the cache, and then records the file.
///
/// The file row follows the rows of the file, so an interrupted copy does not count.
fn download_file(
    connection: &AnalysisDatabase,
    file: &RemoteFile,
    parameters: &Parameters,
) -> Result<()> {
    let mut name = Parameters::from([("data_file".into(), SqlValue::Text(file.data_file.clone()))]);
    let mut parameters = parameters.clone();
    parameters.extend(name.clone());
    name.insert("visibility".into(), file.visibility.clone().into());
    connection.retry_transaction(|| {
        connection.execute(sql!("extract/insert_cache_players"), &parameters)?;
        connection.execute(sql!("extract/insert_cache_file"), &name)
    })
}

fn set_threads(database: &AnalysisDatabase, threads: u16) -> Result<()> {
    database.execute(
        sql!("extract/set_threads"),
        &Parameters::from([("threads".into(), i64::from(threads).into())]),
    )
}

fn build_cohort_parameters(cohort: &Cohort) -> Parameters {
    Parameters::from([
        ("match_mode".into(), SqlValue::Text(MATCH_MODE.into())),
        ("game_mode".into(), SqlValue::Text(GAME_MODE.into())),
        (
            "since".into(),
            SqlValue::Timestamp(TimeUnit::Second, cohort.since),
        ),
        (
            "minimum_badge".into(),
            i64::from(cohort.ranks.minimum.badge()).into(),
        ),
        (
            "maximum_badge".into(),
            i64::from(cohort.ranks.maximum.badge()).into(),
        ),
    ])
}

fn load_item_assets(database: &AnalysisDatabase, paths: &RunPaths) -> Result<()> {
    let document = read_json(&paths.raw.join(SHOP_ITEMS_FILE))?;
    crate::sources::validate_shop(array(&document)?)?;
    let rows = array(&document)?
        .iter()
        .map(build_item_asset_row)
        .collect::<Result<Vec<_>>>()?;
    database.execute(sql!("extract/create_item_assets"), &Parameters::new())?;
    database.insert_rows(sql!("extract/insert_item_assets"), &rows)
}

fn build_item_asset_row(item: &Value) -> Result<Vec<SqlValue>> {
    let asset = crate::item_effects::ItemAsset::from_shop_row(item)?;
    Ok(vec![
        SqlValue::UBigInt(asset.item_id),
        asset.item_name.into(),
        asset.class_name.into(),
        SqlValue::UBigInt(u64::from(asset.tier)),
        SqlValue::UBigInt(u64::from(asset.cost)),
        asset.slot.into(),
        asset.component_items_json.into(),
    ])
}

fn create_match_folds(database: &AnalysisDatabase, cohort: &Cohort) -> Result<()> {
    database.execute(
        sql!("extract/create_split_boundaries"),
        &Parameters::from([
            (
                "minimum_badge".into(),
                i64::from(cohort.ranks.minimum.badge()).into(),
            ),
            (
                "maximum_badge".into(),
                i64::from(cohort.ranks.maximum.badge()).into(),
            ),
        ]),
    )?;
    // The boundaries are quantiles of the match start times. An empty cohort has none.
    let matches = database.count(
        sql!("extract/count_table_rows"),
        &Parameters::from([("table".into(), SqlValue::Text("player_matches".into()))]),
    )?;
    if matches == 0 {
        return Err(Error::new(
            "The match window has no ranked matches. Sync again later in the patch",
        ));
    }
    database.execute(
        sql!("extract/create_match_folds"),
        &Parameters::from([("test_fold".into(), SqlValue::Text(TEST_FOLD.into()))]),
    )
}

fn collect_extraction_counts(database: &AnalysisDatabase) -> Result<ExtractionRecord> {
    let count_rows = |table: &str| {
        database.count(
            sql!("extract/count_table_rows"),
            &Parameters::from([("table".into(), SqlValue::Text(table.into()))]),
        )
    };
    Ok(ExtractionRecord {
        player_matches: count_rows("player_matches")?,
        match_folds: count_rows("match_folds")?,
        purchases: count_rows("purchases")?,
        heroes: database.count(sql!("extract/count_heroes"), &Parameters::new())?,
        source_snapshot_version: database
            .count(sql!("extract/select_source_snapshot"), &Parameters::new())?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> Result<AnalysisDatabase> {
        let database = AnalysisDatabase::open(
            Path::new(":memory:"),
            ExtractionResources {
                memory_limit_mb: 128,
                threads: 1,
            },
        )?;
        database.execute(
            "SET autoinstall_known_extensions = false; SET autoload_known_extensions = false",
            &Parameters::new(),
        )?;
        Ok(database)
    }

    #[test]
    fn verify_insertions_and_inline_deletions() -> Result<()> {
        let db = fixture()?;
        let empty = Parameters::new();
        db.execute("CREATE SCHEMA remote;
            CREATE SCHEMA remote_cache;
            CREATE TABLE history(snapshot_id BIGINT, snapshot_time TIMESTAMPTZ,schema_version BIGINT, changes MAP(VARCHAR,VARCHAR[]));
            CREATE MACRO remote.snapshots() AS TABLE SELECT snapshot_id,snapshot_time,schema_version,changes FROM history;
            INSERT INTO history VALUES (1,now(),1,MAP {'inlined_insert':['1']}),(2,now(),1,MAP {'tables_inserted_into':['1']}),(3,now(),1,MAP {'inlined_delete':['1']});
            CREATE TABLE remote_cache.snapshot_identity AS SELECT snapshot_id,snapshot_time,schema_version FROM history WHERE snapshot_id=1;
            CREATE TABLE remote_files AS SELECT 'a' AS data_file,'stable' AS visibility;
            CREATE TABLE remote_cache.files AS SELECT data_file,visibility FROM remote_files;
            CREATE TABLE remote_cache.players AS SELECT data_file FROM remote_files",&empty)?;
        assert_eq!(
            db.count(
                sql!("extract/verify_snapshot_history"),
                &Parameters::from([("version".into(), SqlValue::UBigInt(2))])
            )?,
            1
        );
        refresh_cache_visibility(&db, 2)?;
        assert_eq!(
            db.count("SELECT count(*) FROM remote_cache.players", &empty)?,
            1
        );
        refresh_cache_visibility(&db, 3)?;
        assert_eq!(
            db.count("SELECT count(*) FROM remote_cache.players", &empty)?,
            0
        );
        Ok(())
    }

    #[test]
    fn invalidate_a_file_when_its_delete_metadata_changes() -> Result<()> {
        let db = fixture()?;
        let empty = Parameters::new();
        db.execute("CREATE SCHEMA remote_cache;
           CREATE TABLE metadata(data_file VARCHAR, data_file_size_bytes BIGINT, data_file_footer_size BIGINT, delete_file VARCHAR,delete_file_size_bytes BIGINT,delete_file_footer_size BIGINT);
           INSERT INTO metadata VALUES ('a', 1024, 1, NULL, NULL, NULL),('b', 2048, 1, NULL, NULL, NULL);
           CREATE MACRO ducklake_list_files(c,t,snapshot_version:=NULL) AS TABLE
           SELECT data_file,data_file_size_bytes,data_file_footer_size,delete_file,delete_file_size_bytes,delete_file_footer_size FROM metadata WHERE snapshot_version IS NOT NULL",&empty)?;
        let params = Parameters::from([("version".into(), SqlValue::UBigInt(1))]);
        db.execute(sql!("extract/create_remote_files"), &params)?;
        db.execute(
            "CREATE TABLE remote_cache.files AS SELECT data_file,visibility FROM remote_files;
            CREATE TABLE remote_cache.players AS SELECT data_file FROM remote_files;
            UPDATE metadata SET delete_file='d' WHERE data_file='a'",
            &empty,
        )?;
        db.execute(sql!("extract/create_remote_files"), &params)?;
        db.execute(sql!("extract/delete_stale_cache_rows"), &empty)?;
        let missing = db.query_rows::<RemoteFile>(sql!("extract/select_missing_files"), &empty)?;
        assert_eq!(missing.len(), 1);
        assert_eq!(missing[0].data_file, "a");
        assert_eq!(
            db.count(
                "SELECT count(*) FROM remote_cache.players WHERE data_file='b'",
                &empty
            )?,
            1
        );
        Ok(())
    }

    #[test]
    fn reject_conflicting_results() -> Result<()> {
        let db = fixture()?;
        let empty = Parameters::new();
        db.execute("CREATE TABLE source_players AS SELECT 1 AS match_id,i AS player_slot,i AS hero_id,
            CASE WHEN i<6 THEN 'Team0' ELSE 'Team1' END AS team, i<6 AS won, true AS rewards_eligible,
            CASE WHEN i<6 THEN 'Win' ELSE 'Loss' END AS player_match_outcome,
            TIMESTAMP '2026-01-01 00:00:00' AS start_time,1200 AS duration_s FROM range(12) AS t(i)",&empty)?;
        for (change, expected) in [
            ("", 1),
            ("UPDATE source_players SET won=NOT won", 0),
            (
                "UPDATE source_players SET won=player_slot<6,team=CASE WHEN player_slot%2=0 THEN 'Team0' ELSE 'Team1' END",
                0,
            ),
        ] {
            if !change.is_empty() {
                db.execute(change, &empty)?;
            }
            db.execute(
                sql!("extract/create_eligible_matches"),
                &Parameters::from([("as_of_epoch_s".into(), SqlValue::BigInt(1_800_000_000))]),
            )?;
            assert_eq!(
                db.count("SELECT count(*) FROM eligible_matches", &empty)?,
                expected
            );
        }
        Ok(())
    }

    #[test]
    fn use_one_snapshot_value_for_every_purchase() -> Result<()> {
        let db = fixture()?;
        let empty = Parameters::new();
        db.execute(
            r#"CREATE TABLE eligible_matches AS SELECT 1 AS match_id;
               CREATE TABLE item_assets AS SELECT 42 AS item_id;
               CREATE TABLE source_players AS SELECT
                   1 AS match_id, 0 AS player_slot, 1 AS hero_id, 80 AS average_badge,
                   900 AS duration_s, 0 AS player_rank_initial_calibration_games,
                   [42] AS "items.item_id", [605] AS "items.game_time_s",
                   [0] AS "items.sold_time_s", [0] AS "items.imbued_ability_id",
                   [600,600] AS "stats.time_stamp_s", [5000,5000] AS "stats.net_worth""#,
            &empty,
        )?;
        db.execute(sql!("extract/create_player_snapshots"), &empty)?;
        assert_eq!(
            db.count("SELECT count(*) FROM player_snapshots", &empty)?,
            1
        );
        db.execute(sql!("extract/create_purchases"), &empty)?;
        assert_eq!(
            db.count("SELECT own_net_worth_at_buy FROM purchases", &empty)?,
            5000
        );
        for values in ["[5000,9000]", "[9000,5000]"] {
            db.execute(
                &format!(r#"UPDATE source_players SET "stats.net_worth" = {values}"#),
                &empty,
            )?;
            let result = db.execute(sql!("extract/create_player_snapshots"), &empty);
            assert!(result.is_err_and(|e| e.to_string().contains("Conflicting net worth")));
        }
        Ok(())
    }

    #[test]
    fn apply_rank_and_mode_corrections_before_cohort_selection() -> Result<()> {
        let db = fixture()?;
        let empty = Parameters::new();
        db.execute(
            r#"ATTACH ':memory:' AS remote;
               ATTACH ':memory:' AS remote_cache;
               CREATE TABLE remote.main.match_player AS
               SELECT 1 AS match_id, i+1 AS account_id, i AS player_slot,
                   CASE WHEN i < 6 THEN 'Team0' ELSE 'Team1' END AS team,
                   i+1 AS hero_id, 80 AS average_badge, i < 6 AS won,
                   TIMESTAMP '2026-01-01 00:00:00' AS start_time,
                   1200 AS duration_s, true AS rewards_eligible,
                   CASE WHEN i < 6 THEN 'Win' ELSE 'Loss' END AS player_match_outcome,
                   0 AS player_rank_initial_calibration_games,
                   [42] AS "items.item_id", [605] AS "items.game_time_s",
                   [0] AS "items.sold_time_s", [0] AS "items.imbued_ability_id",
                   [600] AS "stats.time_stamp_s", [5000] AS "stats.net_worth",
                   revision AS created_at,
                   CASE WHEN revision=1 THEN 'original' ELSE 'correction' END AS filename,
                   'Ranked' AS match_mode, 'Normal' AS game_mode
               FROM range(12) AS players(i) CROSS JOIN range(1,3) AS versions(revision)"#,
            &empty,
        )?;
        db.execute(sql!("extract/create_cache_tables"), &empty)?;
        let filters = Parameters::from([
            ("match_mode".into(), SqlValue::Text(MATCH_MODE.into())),
            ("game_mode".into(), SqlValue::Text(GAME_MODE.into())),
            ("minimum_badge".into(), 60_i64.into()),
            ("maximum_badge".into(), 85_i64.into()),
            ("since".into(), SqlValue::Text("2025-12-31".into())),
        ]);
        let mut file = filters.clone();
        file.insert("data_file".into(), SqlValue::Text("original".into()));
        db.execute(sql!("extract/insert_cache_players"), &file)?;
        let mut catalog = filters;
        catalog.insert("read_all".into(), false.into());
        check_eligible_matches(&db, &catalog, 1)?;
        db.execute(sql!("extract/create_player_matches"), &empty)?;
        db.execute(sql!("extract/create_player_snapshots"), &empty)?;
        db.execute(sql!("extract/create_team_snapshots"), &empty)?;
        assert_eq!(
            db.count(
                "SELECT count(*) FROM team_snapshots WHERE team_net_worth=30000",
                &empty
            )?,
            2
        );
        db.execute(
            "UPDATE remote.main.match_player SET average_badge=90 WHERE created_at=2",
            &empty,
        )?;
        file.insert("data_file".into(), SqlValue::Text("correction".into()));
        db.execute(sql!("extract/insert_cache_players"), &file)?;
        assert_eq!(db.count(r#"SELECT count(*) FROM remote_cache.players WHERE NOT in_cohort AND "items.item_id" IS NULL"#, &empty)?, 12);
        check_eligible_matches(&db, &catalog, 0)?;
        db.execute("DELETE FROM remote_cache.players WHERE data_file='correction';
            UPDATE remote.main.match_player SET filename='ducklake_inlined_data_1' WHERE created_at=2", &empty)?;
        check_eligible_matches(&db, &catalog, 0)?;
        db.execute("DELETE FROM remote_cache.players", &empty)?;
        catalog.insert("read_all".into(), true.into());
        check_eligible_matches(&db, &catalog, 0)?;
        db.execute("UPDATE remote.main.match_player SET average_badge=80, match_mode='Casual' WHERE created_at=2", &empty)?;
        check_eligible_matches(&db, &catalog, 0)?;
        db.execute(
            "UPDATE remote.main.match_player SET created_at=0 WHERE created_at=2",
            &empty,
        )?;
        check_eligible_matches(&db, &catalog, 1)
    }

    fn check_eligible_matches(
        db: &AnalysisDatabase,
        catalog: &Parameters,
        expected: u64,
    ) -> Result<()> {
        db.execute(sql!("extract/create_catalog_players"), catalog)?;
        db.execute(
            sql!("extract/create_source_players"),
            &Parameters::from([("as_of".into(), SqlValue::Text("2026-01-02".into()))]),
        )?;
        db.execute(
            sql!("extract/create_eligible_matches"),
            &Parameters::from([("as_of_epoch_s".into(), SqlValue::BigInt(1_800_000_000))]),
        )?;
        assert_eq!(
            db.count("SELECT count(*) FROM eligible_matches", &Parameters::new())?,
            expected
        );
        Ok(())
    }
}
