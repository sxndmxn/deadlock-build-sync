use std::fs;
use std::path::Path;
use std::time::{Duration, SystemTime};

use deadlock_analysis::{
    CohortRecord, EXTRACTION_SQL_SHA256, ExtractionRecord, ExtractionResources,
    MANIFEST_SCHEMA_VERSION, RefreshRequest, RunManifest, RunPaths, SOURCE_FILES, SourceRecord,
    extract_run,
};
use deadlock_data::{Error, RankRange, Result, atomic_write_json, fingerprint};
use serde_json::{Value, json};

#[test]
fn check_resume_sources() -> Result<()> {
    let root = tempfile::tempdir()?;
    let request = create_request(root.path());
    let paths = RunPaths::create(root.path(), request.run_id.as_deref())?;
    let manifest = create_snapshot(&paths)?;
    drop(extract_run(&request)?);
    for name in SOURCE_FILES {
        let path = paths.raw.join(name);
        fs::write(&path, "{\n  \"reference\": 1\n}\n")?;
        drop(extract_run(&request)?);
        atomic_write_json(&path, &json!({"reference":2}))?;
        require_rejection(&request, name)?;
        fs::write(&path, b"malformed JSON")?;
        require_rejection(&request, name)?;
        fs::remove_file(&path)?;
        require_rejection(&request, name)?;
        atomic_write_json(&path, &json!({"reference":1}))?;
    }
    check_invalid_fingerprints(&request, &paths, &manifest)?;
    check_changed_extraction_sql(&request, &paths, &manifest)?;
    atomic_write_json(&paths.manifest(), &manifest)?;
    drop(extract_run(&request)?);
    if fs::read(paths.database())? != b"extraction marker" {
        return Err(Error::new("Resume changed the extracted database"));
    }
    fs::write(paths.database(), b"substituted")?;
    require_rejection(&request, "another database")?;
    fs::write(paths.database(), b"extraction marker")?;
    fs::write(paths.raw.join("api-inputs.json"), b"{}")?;
    require_rejection(&request, "unexpected API input")?;
    check_run_removal(root.path())
}

/// Removal must keep the current run, named runs, locked runs, and new runs.
/// It must remove old automatic runs with or without an unlocked lock file.
fn check_run_removal(root: &Path) -> Result<()> {
    let results = root.join("results");
    for name in [
        "20261001T000000Z",
        "20261002T000000Z",
        "20261005T000000Z",
        "named-run",
    ] {
        fs::create_dir_all(results.join(name).join("raw"))?;
    }
    for name in ["20261003T000000Z", "20261006T000000Z"] {
        fs::create_dir_all(results.join(name))?;
        fs::File::create(results.join(name).join(".refresh.lock"))?;
    }
    let lock = fs::File::open(results.join("20261003T000000Z").join(".refresh.lock"))?;
    lock.lock_shared()?;
    let two_hours_ago = SystemTime::now() - Duration::from_secs(7200);
    for name in [
        "20261001T000000Z",
        "20261002T000000Z",
        "20261003T000000Z",
        "20261006T000000Z",
    ] {
        fs::File::open(results.join(name))?.set_modified(two_hours_ago)?;
    }
    let mut request = create_request(root);
    request.run_id = Some("20261004T000000Z".into());
    create_snapshot(&RunPaths::create(root, request.run_id.as_deref())?)?;
    let removed = extract_run(&request)?.remove_other_automatic_runs();
    drop(lock);
    let mut remaining = fs::read_dir(&results)?
        .map(|entry| Ok(entry?.file_name().to_string_lossy().into_owned()))
        .collect::<Result<Vec<_>>>()?;
    remaining.sort();
    if removed != 3
        || remaining
            != [
                "20261003T000000Z",
                "20261004T000000Z",
                "20261005T000000Z",
                "named-run",
                "reference",
            ]
    {
        return Err(Error::new(format!(
            "Run removal removed {removed} runs and kept {remaining:?}"
        )));
    }
    Ok(())
}

fn create_request(root: &Path) -> RefreshRequest {
    RefreshRequest {
        root: root.into(),
        run_id: Some("reference".into()),
        since: None,
        as_of: None,
        ranks: RankRange::default(),
        extraction_resources: ExtractionResources {
            memory_limit_mb: 64,
            threads: 1,
        },
        resume: true,
        api_base_url: "http://127.0.0.1:1".into(),
    }
}

/// Writes a complete run manifest and returns it as JSON for the malformed cases.
fn create_snapshot(paths: &RunPaths) -> Result<Value> {
    let ranks = RankRange::default();
    let document = json!({"reference":1});
    let mut source_sha256 = std::collections::BTreeMap::new();
    for name in SOURCE_FILES {
        atomic_write_json(&paths.raw.join(name), &document)?;
        source_sha256.insert(name.to_owned(), fingerprint(&document)?);
    }
    let manifest = RunManifest {
        schema_version: MANIFEST_SCHEMA_VERSION,
        run_id: paths
            .run
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or_else(|| Error::new("Missing run name"))?
            .into(),
        api_origin: "http://127.0.0.1:1".into(),
        database_sha256: Some(deadlock_data::sha256(b"extraction marker")),
        api_sha256: std::collections::BTreeMap::new(),
        method: deadlock_guides::HERO_BUILD_METHOD.into(),
        rules: None,
        completed: false,
        ability_start: deadlock_data::parse_timestamp("2026-10-10T00:00:00Z")?,
        development_end: None,
        cohort: CohortRecord {
            minimum_badge: ranks.minimum.badge(),
            maximum_badge: ranks.maximum.badge(),
            since: "2026-10-10T00:00:00Z".into(),
            as_of: "2026-10-11T00:00:00Z".into(),
            match_mode: "Ranked".into(),
            game_mode: "Normal".into(),
        },
        sources: SourceRecord {
            client_version: 1,
            active_heroes: 1,
            shop_items: 1,
            source_sha256,
        },
        extraction: Some(ExtractionRecord {
            player_matches: 100,
            match_folds: 100,
            purchases: 100,
            heroes: 1,
            source_snapshot_version: 1,
        }),
        extraction_sql_sha256: Some(EXTRACTION_SQL_SHA256.into()),
    };
    manifest.write(paths)?;
    fs::write(paths.database(), b"extraction marker")?;
    deadlock_data::read_json(&paths.manifest())
}

/// A run extracted with other SQL cannot be resumed. A missing fingerprint also prevents reuse.
fn check_changed_extraction_sql(
    request: &RefreshRequest,
    paths: &RunPaths,
    manifest: &Value,
) -> Result<()> {
    let mut changed = manifest.clone();
    changed["extraction_sql_sha256"] = json!("0".repeat(64));
    atomic_write_json(&paths.manifest(), &changed)?;
    require_rejection(request, "changed extraction SQL")?;
    let mut unknown = manifest.clone();
    unknown
        .as_object_mut()
        .ok_or_else(|| Error::new("Reference manifest is not an object"))?
        .remove("extraction_sql_sha256");
    atomic_write_json(&paths.manifest(), &unknown)?;
    require_rejection(request, "missing SQL hash")?;
    Ok(())
}

fn check_invalid_fingerprints(
    request: &RefreshRequest,
    paths: &RunPaths,
    manifest: &Value,
) -> Result<()> {
    for hashes in [Value::Null, json!({}), json!([])] {
        let mut invalid = manifest.clone();
        invalid["sources"]["source_sha256"] = hashes;
        atomic_write_json(&paths.manifest(), &invalid)?;
        require_rejection(request, "missing fingerprint map")?;
    }
    for value in [
        Value::Null,
        json!(1),
        json!("invalid"),
        json!("A".repeat(64)),
    ] {
        let mut invalid = manifest.clone();
        invalid["sources"]["source_sha256"]["heroes.json"] = value;
        atomic_write_json(&paths.manifest(), &invalid)?;
        require_rejection(request, "malformed fingerprint")?;
    }
    for replace_name in [false, true] {
        let mut invalid = manifest.clone();
        let hashes = invalid["sources"]["source_sha256"]
            .as_object_mut()
            .ok_or_else(|| Error::new("Reference fingerprints are missing"))?;
        if replace_name {
            hashes.remove("heroes.json");
        }
        hashes.insert("../outside.json".into(), fingerprint(&json!({}))?.into());
        atomic_write_json(&paths.manifest(), &invalid)?;
        require_rejection(request, "unexpected source name")?;
    }
    Ok(())
}

fn require_rejection(request: &RefreshRequest, case: &str) -> Result<()> {
    if extract_run(request).is_ok() {
        return Err(Error::new(format!("Resume accepted {case}")));
    }
    Ok(())
}

#[test]
fn verify_completed_api_inputs() -> Result<()> {
    let root = tempfile::tempdir()?;
    let request = create_request(root.path());
    let paths = RunPaths::create(root.path(), request.run_id.as_deref())?;
    create_snapshot(&paths)?;
    let mut manifest = RunManifest::read(&paths)?;
    manifest.completed = true;
    manifest.rules = Some(deadlock_guides::BuildRules::default());
    manifest.development_end = Some(manifest.ability_start + 1234);
    let names = ["api-inputs.json", "development-ability-inputs.json"];
    for name in names {
        let path = paths.raw.join(name);
        fs::write(&path, b"{}")?;
        manifest
            .api_sha256
            .insert(name.to_owned(), deadlock_data::file_sha256(&path)?);
    }
    manifest.write(&paths)?;
    drop(extract_run(&request)?);
    let mut inconsistent = manifest.clone();
    inconsistent.ability_start -= 1;
    inconsistent.write(&paths)?;
    require_rejection(&request, "early ability request")?;
    manifest.write(&paths)?;
    for name in names {
        let path = paths.raw.join(name);
        fs::write(&path, b"[]")?;
        require_rejection(&request, "changed API record")?;
        fs::remove_file(&path)?;
        require_rejection(&request, "missing API record")?;
        fs::write(&path, b"{}")?;
    }
    let mut other = request;
    other.api_base_url = "http://127.0.0.1:2".into();
    require_rejection(&other, "another API origin")
}

#[test]
fn bind_ability_requests_to_the_cohort_and_development_cutoff() -> Result<()> {
    use deadlock_analysis::{AnalysisDatabase, Parameters, produce_hero_builds};
    use deadlock_guides::BuildRules;
    use deadlock_input::{ApiOptions, DeadlockApi};

    let root = tempfile::tempdir()?;
    let request = create_request(root.path());
    let resources = request.extraction_resources;
    let paths = RunPaths::create(root.path(), request.run_id.as_deref())?;
    create_snapshot(&paths)?;
    let mut manifest = RunManifest::read(&paths)?;
    for (name, value) in [
        ("heroes.json", json!([{"id": 1, "name": "Reference"}])),
        (
            "patches.json",
            json!([{
                "title":"Reference patch",
                "pub_date":"2026-10-05T00:00:00Z",
                "source":"steam", "guid":"reference-patch","content":"Reference"
            }]),
        ),
    ] {
        atomic_write_json(&paths.raw.join(name), &value)?;
        manifest
            .sources
            .source_sha256
            .insert(name.into(), fingerprint(&value)?);
    }
    fs::remove_file(paths.database())?;
    // Omit the assembly tables to stop after the two request checkpoints.
    let db = AnalysisDatabase::open(&paths.database(), resources)?;
    db.execute(
        "CREATE TABLE split_boundaries AS SELECT 1791650000 AS development_end",
        &Parameters::new(),
    )?;
    drop(db);
    manifest.database_sha256 = Some(deadlock_data::file_sha256(&paths.database())?);
    let main = concat!(
        "/v1/analytics/ability-order-stats?game_mode=normal&hero_id=1&match_mode=ranked",
        "&max_ability_upgrades=16&max_average_badge=115&max_unix_timestamp=1791676800",
        "&min_ability_upgrades=1&min_average_badge=61&min_matches=10&min_unix_timestamp=1791590400"
    );
    let development = concat!(
        "/v1/analytics/ability-order-stats?game_mode=normal&hero_id=1&match_mode=ranked",
        "&max_ability_upgrades=16&max_average_badge=115&max_unix_timestamp=1791650000",
        "&min_ability_upgrades=1&min_average_badge=61&min_matches=10&min_unix_timestamp=1791590400"
    );
    let variant = concat!(
        "/v1/analytics/ability-order-stats?game_mode=normal&hero_id=1&include_item_ids=42&match_mode=ranked",
        "&max_ability_upgrades=16&max_average_badge=115&max_unix_timestamp=1791676800",
        "&min_ability_upgrades=1&min_average_badge=61&min_matches=10&min_unix_timestamp=1791590400"
    );
    let responses = vec![
        ("/v1/assets/client-versions", 200, json!([1])),
        ("/v1/assets/build-tags?client_version=1", 200, json!([])),
        (main, 200, json!([])),
        (development, 200, json!([])),
        (variant, 200, json!([])),
    ];
    super::freshness_checks::with_reference_api(responses, |url| {
        manifest.api_origin = url.into();
        manifest.write(&paths)?;
        let build = || produce_hero_builds(&paths, resources, url, &BuildRules::default());
        assert!(build().is_err());
        let mut saved = RunManifest::read(&paths)?;
        assert_eq!(saved.development_end, Some(1_791_650_000));
        assert_eq!(saved.api_sha256.len(), 2);
        let api = DeadlockApi::new(ApiOptions {
            base_url: url.into(),
            as_of_timestamp: deadlock_data::parse_timestamp(&saved.cohort.as_of)?,
            ..ApiOptions::default()
        })?;
        assert!(
            api.ability_order_stats(1, saved.ability_start, 10, &[42])?
                .is_empty()
        );
        let name = "api-inputs.json";
        let path = paths.raw.join(name);
        atomic_write_json(&path, &json!({"build_tags": [], "ability_orders": []}))?;
        saved
            .api_sha256
            .insert(name.into(), deadlock_data::file_sha256(&path)?);
        saved.completed = true;
        saved.write(&paths)?;
        let error = build()
            .err()
            .ok_or_else(|| Error::new("Accepted an incomplete record"))?;
        assert!(error.to_string().contains("completed run lacks a request"));
        Ok(())
    })
}
