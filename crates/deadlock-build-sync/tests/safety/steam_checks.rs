use std::cell::Cell;
use std::collections::BTreeSet;
use std::fs;

use base64::Engine as _;
use deadlock_data::{Error, Result, atomic_write_json};
use deadlock_steam::{
    CacheLocation, CacheUpdateRequest, ProcessInspection, SteamCache, backup_directory, decode_kv3,
    encode_kv3, install_cache_update, prepare_cache_update, read_cache, restore_latest,
};
use serde_json::{Value, json};

use super::reference_data::{create_cache, create_managed_build, create_snapshot};

#[derive(Debug, Default)]
struct ReferenceProcesses {
    inspections: Cell<usize>,
    reject_at: Option<usize>,
}

impl ProcessInspection for ReferenceProcesses {
    fn require_stopped(&self) -> Result<()> {
        let inspection = self.inspections.get() + 1;
        self.inspections.set(inspection);
        if self.reject_at == Some(inspection) {
            return Err(Error::new(
                "Reference process inspection rejected the write",
            ));
        }
        Ok(())
    }
}

#[test]
fn check_invalid_backups() -> Result<()> {
    for fingerprint in [
        None,
        Some(Value::Null),
        Some(json!(7)),
        Some(json!("invalid")),
        Some(json!("0".repeat(64))),
    ] {
        check_invalid_backup(fingerprint)?;
    }
    Ok(())
}

#[test]
fn check_reference_fixture() -> Result<()> {
    let encoded = include_str!("../../../../tests/fixtures/keyvalues3-v5.kv3.b64");
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(encoded.split_ascii_whitespace().collect::<String>())
        .map_err(|error| Error::new(format!("Reference fixture is invalid: {error}")))?;
    let document = decode_kv3(&bytes)?;
    if decode_kv3(&encode_kv3(&document)?)? != document {
        return Err(Error::new("KV3 reference serialization changed values"));
    }
    Ok(())
}

#[test]
fn read_build_with_omitted_fields() -> Result<()> {
    let envelope = deadlock_steam::wrap_hero_build(vec![8, 27])?;
    let build = deadlock_steam::decode_hero_build(&envelope)?;
    assert_eq!(build.build_id, Some(27));
    assert_eq!(build.name, None);
    assert_eq!(build.details, None);
    let metadata = deadlock_steam::parse_hero_build_metadata(&envelope)?;
    assert_eq!(metadata.private_build_id(7), Some(27));
    Ok(())
}

fn create_location(root: &std::path::Path) -> Result<CacheLocation> {
    let snapshot = create_snapshot();
    let cache_path = root.join("cache.kv3");
    fs::write(&cache_path, encode_kv3(&create_cache(&snapshot)?)?)?;
    Ok(CacheLocation {
        account_id: 7,
        cache_path,
        app_directory: root.join("app"),
    })
}

#[test]
fn check_installation() -> Result<()> {
    let root = tempfile::tempdir()?;
    let location = create_location(root.path())?;
    let original = read_cache(&location.cache_path)?;
    let snapshot = create_snapshot();
    let builds = [create_managed_build(&snapshot)?];
    let expected = BTreeSet::from([1]);
    let request = CacheUpdateRequest {
        builds: &builds,
        account_id: 7,
        timestamp: 1,
        snapshot: &snapshot,
        expected_hero_ids: &expected,
    };
    let update = prepare_cache_update(&original, &request)?;
    let state = root.path().join("state");
    let result = install_cache_update(&location, &update, &state, &ReferenceProcesses::default())?;
    let backup = result
        .backup_directory
        .ok_or_else(|| Error::new("Installation did not create a backup"))?;
    if !result.changed
        || result.created != 1
        || read_cache(&backup.join("cached_hero_builds.kv3"))?.bytes() != original.bytes()
    {
        return Err(Error::new(
            "Installation backup does not preserve the original cache",
        ));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(backup.metadata()?.permissions().mode() & 0o777, 0o700);
        for entry in fs::read_dir(&backup)? {
            assert_eq!(entry?.metadata()?.permissions().mode() & 0o777, 0o600);
        }
    }
    let installed = read_cache(&location.cache_path)?;
    if !state.join("locks/7.lock").is_file()
        || root.path().join(".deadlock-build-sync.lock").exists()
        || update.build_ids().values().copied().collect::<Vec<_>>() != [1]
    {
        return Err(Error::new(
            "Installation used an incorrect lock path or local ID",
        ));
    }
    check_preserved_values(&original, &installed)?;
    let repeated = prepare_cache_update(&installed, &request)?;
    let result =
        install_cache_update(&location, &repeated, &state, &ReferenceProcesses::default())?;
    if result.changed
        || result.backup_directory.is_some()
        || read_cache(&location.cache_path)?.bytes() != installed.bytes()
    {
        return Err(Error::new("Repeated installation changed the Steam cache"));
    }
    Ok(())
}

fn check_preserved_values(original: &SteamCache, installed: &SteamCache) -> Result<()> {
    for section in ["Favorites", "LastUsedBuilds", "SavedLastUsed"] {
        if original.document().root.field(section)? != installed.document().root.field(section)? {
            return Err(Error::new(format!(
                "Installation changed section {section}"
            )));
        }
    }
    let previous = original.document().root.field("Unpublished")?.array()?;
    let current = installed.document().root.field("Unpublished")?.array()?;
    if !current.starts_with(previous) {
        return Err(Error::new("Installation changed unrelated private builds"));
    }
    Ok(())
}

#[test]
fn check_write_guards() -> Result<()> {
    for reject_at in [1, 2] {
        let root = tempfile::tempdir()?;
        let location = create_location(root.path())?;
        let original = read_cache(&location.cache_path)?;
        let snapshot = create_snapshot();
        let builds = [create_managed_build(&snapshot)?];
        let expected = BTreeSet::from([1]);
        let update = prepare_cache_update(
            &original,
            &CacheUpdateRequest {
                builds: &builds,
                account_id: 7,
                timestamp: 1,
                snapshot: &snapshot,
                expected_hero_ids: &expected,
            },
        )?;
        let processes = ReferenceProcesses {
            reject_at: Some(reject_at),
            ..ReferenceProcesses::default()
        };
        let state = root.path().join("state");
        if install_cache_update(&location, &update, &state, &processes).is_ok()
            || read_cache(&location.cache_path)?.bytes() != original.bytes()
        {
            return Err(Error::new(
                "Process rejection failed to preserve the original cache",
            ));
        }
        // A rejection before the write leaves no backup. A rejection at the write leaves the
        // backup of the original only: no recovery backup, so the write did not happen.
        let backups = backup_directory(&state, &location);
        let backup_count = if backups.is_dir() {
            fs::read_dir(&backups)?.count()
        } else {
            0
        };
        if backup_count != reject_at - 1 {
            return Err(Error::new(format!(
                "Process rejection {reject_at} left {backup_count} backups, so a write happened"
            )));
        }
        let concurrent = encode_kv3(&deadlock_steam::Kv3Document::generic(
            deadlock_steam::Kv3Value::new(deadlock_steam::Kv3Kind::Object(vec![(
                "reference".into(),
                deadlock_steam::Kv3Value::new(deadlock_steam::Kv3Kind::Unsigned(2)),
            )])),
        ))?;
        fs::write(&location.cache_path, &concurrent)?;
        if install_cache_update(
            &location,
            &update,
            &root.path().join("state"),
            &ReferenceProcesses::default(),
        )
        .is_ok()
            || fs::read(&location.cache_path)? != concurrent
        {
            return Err(Error::new(
                "Installation replaced a concurrent cache change",
            ));
        }
    }
    Ok(())
}

fn check_invalid_backup(fingerprint: Option<Value>) -> Result<()> {
    let root = tempfile::tempdir()?;
    let location = create_location(root.path())?;
    let original = fs::read(&location.cache_path)?;
    let state = root.path().join("state");
    let backup = backup_directory(&state, &location).join("reference");
    fs::create_dir_all(&backup)?;
    fs::write(backup.join("cached_hero_builds.kv3"), &original)?;
    let mut manifest = json!({"account_id":7,"cache_path":location.cache_path.canonicalize()?,"created_at":"2026-01-01T00:00:00Z"});
    if let Some(fingerprint) = fingerprint {
        manifest["cache_sha256"] = fingerprint;
    }
    atomic_write_json(&backup.join("manifest.json"), &manifest)?;
    if restore_latest(&location, &state, &ReferenceProcesses::default()).is_ok()
        || fs::read(&location.cache_path)? != original
        || fs::read_dir(backup_directory(&state, &location))?.count() != 1
    {
        return Err(Error::new("Restore accepted an invalid backup fingerprint"));
    }
    Ok(())
}

#[test]
fn check_valid_restore() -> Result<()> {
    let root = tempfile::tempdir()?;
    let location = create_location(root.path())?;
    let original = fs::read(&location.cache_path)?;
    let snapshot = create_snapshot();
    let builds = [create_managed_build(&snapshot)?];
    let expected = BTreeSet::from([1]);
    let update = prepare_cache_update(
        &read_cache(&location.cache_path)?,
        &CacheUpdateRequest {
            builds: &builds,
            account_id: 7,
            timestamp: 1,
            snapshot: &snapshot,
            expected_hero_ids: &expected,
        },
    )?;
    let state = root.path().join("state");
    install_cache_update(&location, &update, &state, &ReferenceProcesses::default())?;
    let installed = fs::read(&location.cache_path)?;
    let mut next_snapshot = create_snapshot();
    next_snapshot.snapshot_id = "1".repeat(64);
    let alternate = [create_managed_build(&next_snapshot)?];
    let rejected = prepare_cache_update(
        &read_cache(&location.cache_path)?,
        &CacheUpdateRequest {
            builds: &alternate,
            account_id: 7,
            timestamp: 2,
            snapshot: &next_snapshot,
            expected_hero_ids: &expected,
        },
    )?;
    assert!(
        install_cache_update(
            &location,
            &rejected,
            &state,
            &ReferenceProcesses {
                inspections: Cell::new(0),
                reject_at: Some(2)
            }
        )
        .is_err()
    );
    assert_eq!(fs::read(&location.cache_path)?, installed);
    let backups = backup_directory(&state, &location);
    let denied = ReferenceProcesses {
        inspections: Cell::new(0),
        reject_at: Some(2),
    };
    assert!(restore_latest(&location, &state, &denied).is_err());
    assert_eq!(fs::read(&location.cache_path)?, installed);
    let mut aborted_restore = false;
    for entry in fs::read_dir(&backups)? {
        let record = deadlock_data::read_json(&entry?.path().join("manifest.json"))?;
        if record["operation"] == "restore" {
            assert_eq!(record["state"], "aborted");
            aborted_restore = true;
        }
    }
    assert!(aborted_restore);
    let corrupt = backups.join("broken");
    fs::create_dir(&corrupt)?;
    fs::write(corrupt.join("manifest.json"), b"{")?;
    fs::write(corrupt.join("cached_hero_builds.kv3"), &installed)?;
    let restored = restore_latest(&location, &state, &ReferenceProcesses::default())?;
    if fs::read(&location.cache_path)? != original
        || fs::read(
            restored
                .recovery_backup_directory
                .ok_or_else(|| Error::new("Missing recovery backup"))?
                .join("cached_hero_builds.kv3"),
        )? != installed
    {
        return Err(Error::new(
            "Restore did not preserve the replaced cache in its recovery backup",
        ));
    }
    let repeated = restore_latest(&location, &state, &ReferenceProcesses::default())?;
    if repeated.recovery_backup_directory.is_some()
        || repeated.source_directory != restored.source_directory
        || fs::read(&location.cache_path)? != original
    {
        return Err(Error::new("Repeated restore selected a recovery backup"));
    }
    fs::remove_file(&location.cache_path)?;
    let missing = restore_latest(&location, &state, &ReferenceProcesses::default())?;
    if missing.recovery_backup_directory.is_some() || fs::read(&location.cache_path)? != original {
        return Err(Error::new("Restore failed to recreate the missing cache"));
    }
    Ok(())
}

#[test]
fn recover_interrupted_install_and_select_legacy_backup() -> Result<()> {
    let root = tempfile::tempdir()?;
    let location = create_location(root.path())?;
    let state = root.path().join("state");
    let snapshot = create_snapshot();
    let original = read_cache(&location.cache_path)?;
    let update = prepare_cache_update(
        &original,
        &CacheUpdateRequest {
            builds: &[create_managed_build(&snapshot)?],
            account_id: 7,
            timestamp: 1,
            snapshot: &snapshot,
            expected_hero_ids: &BTreeSet::from([1]),
        },
    )?;
    let processes = ReferenceProcesses::default();
    let backup = install_cache_update(&location, &update, &state, &processes)?
        .backup_directory
        .ok_or_else(|| Error::new("Missing backup"))?;
    let path = backup.join("manifest.json");
    let mut record = deadlock_data::read_json(&path)?;
    record["state"] = "pending".into();
    atomic_write_json(&path, &record)?;
    let installed = fs::read(&location.cache_path)?;
    fs::write(&location.cache_path, b"other")?;
    assert!(restore_latest(&location, &state, &processes).is_err());
    assert_eq!(fs::read(&location.cache_path)?, b"other");
    fs::write(&location.cache_path, &installed)?;
    restore_latest(&location, &state, &processes)?;
    assert_eq!(deadlock_data::read_json(&path)?["state"], "committed");
    assert_eq!(fs::read(&location.cache_path)?, original.bytes());
    let fields = record
        .as_object_mut()
        .ok_or_else(|| Error::new("Invalid manifest"))?;
    for name in [
        "state",
        "operation",
        "replacement_sha256",
        "cache_path_encoding",
        "displaced_path",
    ] {
        fields.remove(name);
    }
    atomic_write_json(&path, &record)?;
    fs::write(&location.cache_path, &installed)?;
    assert!(restore_latest(&location, &state, &processes).is_err());
    assert!(
        deadlock_steam::restore_backup(&location, &state, &processes, Some("../outside")).is_err()
    );
    let id = backup.file_name().and_then(|name| name.to_str());
    deadlock_steam::restore_backup(&location, &state, &processes, id)?;
    assert_eq!(fs::read(&location.cache_path)?, original.bytes());
    Ok(())
}

#[test]
fn reserve_ids_despite_invalid_text() -> Result<()> {
    use deadlock_steam::{Kv3Kind, Kv3Value};
    let root = tempfile::tempdir()?;
    let location = create_location(root.path())?;
    let snapshot = create_snapshot();
    for id in [1, 0, 17] {
        let mut document = create_cache(&snapshot)?;
        let Kv3Kind::Object(fields) = &mut document.root.kind else {
            return Err(Error::new("Missing sections"));
        };
        let section = fields
            .iter_mut()
            .find(|(key, _)| key == "Unpublished")
            .ok_or_else(|| Error::new("Missing section"))?;
        let Kv3Kind::Array(values) = &mut section.1.kind else {
            return Err(Error::new("Missing builds"));
        };
        let bytes = deadlock_steam::wrap_hero_build(vec![42, 1, 255, 8, id, 24, 7])?;
        values.push(Kv3Value::new(Kv3Kind::Blob(bytes)));
        fs::write(&location.cache_path, encode_kv3(&document)?)?;
        let cache = read_cache(&location.cache_path)?;
        let result = prepare_cache_update(
            &cache,
            &CacheUpdateRequest {
                builds: &[create_managed_build(&snapshot)?],
                account_id: 7,
                timestamp: 1,
                snapshot: &snapshot,
                expected_hero_ids: &BTreeSet::from([1]),
            },
        );
        if id == 1 {
            assert_eq!(
                result?.build_ids().values().copied().collect::<Vec<_>>(),
                [2]
            );
        } else {
            assert!(result.is_err());
            assert!(
                deadlock_steam::compare_managed_builds(
                    &cache,
                    7,
                    &std::collections::BTreeMap::new()
                )
                .is_err()
            );
        }
    }
    Ok(())
}

fn prepare_reference_update(
    location: &CacheLocation,
    label: &str,
) -> Result<deadlock_steam::CacheUpdate> {
    let mut snapshot = create_snapshot();
    snapshot.snapshot_id = deadlock_data::sha256(label.as_bytes());
    prepare_cache_update(
        &read_cache(&location.cache_path)?,
        &CacheUpdateRequest {
            builds: &[create_managed_build(&snapshot)?],
            account_id: location.account_id,
            timestamp: 1,
            snapshot: &snapshot,
            expected_hero_ids: &BTreeSet::from([1]),
        },
    )
}

struct ConcurrentWriter<'a> {
    cache: &'a std::path::Path,
    version: Option<&'a [u8]>,
    write_at: usize,
    inspections: Cell<usize>,
}

impl ProcessInspection for ConcurrentWriter<'_> {
    fn require_stopped(&self) -> Result<()> {
        self.inspections.set(self.inspections.get() + 1);
        if self.inspections.get() == self.write_at {
            if let Some(version) = self.version {
                let path = self.cache.with_extension("concurrent");
                fs::write(&path, version)?;
                fs::rename(path, self.cache)?;
            } else {
                fs::remove_file(self.cache)?;
            }
        }
        Ok(())
    }
}

#[test]
fn preserve_concurrent_changes_before_and_after_the_final_cache_check() -> Result<()> {
    for restore in [false, true] {
        // Inspection 2 precedes the digest check. Inspection 3 follows it.
        for inspection in [2, 3] {
            check_concurrent_change(restore, inspection)?;
        }
    }
    Ok(())
}

fn check_concurrent_change(restore: bool, inspection: usize) -> Result<()> {
    let root = tempfile::tempdir()?;
    let location = create_location(root.path())?;
    let state = root.path().join("state");
    let processes = ReferenceProcesses::default();
    let original = fs::read(&location.cache_path)?;
    let initial = prepare_reference_update(&location, "initial")?;
    let first = install_cache_update(&location, &initial, &state, &processes)?
        .backup_directory
        .ok_or_else(|| Error::new("Missing initial backup"))?;
    let previous = fs::read(&location.cache_path)?;
    let update = prepare_reference_update(&location, "second")?;
    let desired = if restore {
        original.as_slice()
    } else {
        update.replacement().bytes()
    };
    let concurrent = prepare_reference_update(&location, "concurrent")?;
    let version = concurrent.replacement().bytes();
    assert_ne!(version, previous);
    assert_ne!(version, desired);
    let writer = ConcurrentWriter {
        cache: &location.cache_path,
        version: Some(version),
        write_at: inspection,
        inspections: Cell::new(0),
    };
    let failure = if restore {
        restore_latest(&location, &state, &writer).err()
    } else {
        install_cache_update(&location, &update, &state, &writer).err()
    }
    .ok_or_else(|| Error::new("The cache write ignored a concurrent change"))?;
    let backup = fs::read_dir(backup_directory(&state, &location))?
        .map(|entry| entry.map(|value| value.path()))
        .collect::<std::io::Result<Vec<_>>>()?
        .into_iter()
        .find(|path| *path != first)
        .ok_or_else(|| Error::new("Missing backup for the interrupted write"))?;
    assert_eq!(fs::read(backup.join("cached_hero_builds.kv3"))?, previous);
    let record = deadlock_data::read_json(&backup.join("manifest.json"))?;
    if inspection == 3 {
        assert_eq!(record["state"], "pending");
        let file = record["exchange_file"]
            .as_str()
            .ok_or_else(|| Error::new("Missing exchange file"))?;
        let retained = location.cache_path.with_file_name(file);
        for path in [&retained, &location.cache_path, &backup] {
            assert!(failure.to_string().contains(&path.display().to_string()));
        }
        assert_eq!(fs::read(&location.cache_path)?, desired);
        assert_eq!(fs::read(&retained)?, version);
        assert!(restore_latest(&location, &state, &processes).is_err());
        assert_eq!(fs::read(&retained)?, version);
        assert_eq!(fs::read(&location.cache_path)?, desired);
    } else {
        assert_eq!(record["state"], "aborted");
        assert_eq!(fs::read(&location.cache_path)?, version);
        let fresh = prepare_reference_update(&location, "later")?;
        install_cache_update(&location, &fresh, &state, &processes)?;
        restore_latest(&location, &state, &processes)?;
        assert_eq!(fs::read(&location.cache_path)?, version);
        let id = first.file_name().and_then(|name| name.to_str());
        deadlock_steam::restore_backup(&location, &state, &processes, id)?;
        assert_eq!(fs::read(&location.cache_path)?, original);
    }
    Ok(())
}

#[test]
fn recover_a_missing_cache_after_a_cancelled_restore() -> Result<()> {
    let root = tempfile::tempdir()?;
    let location = create_location(root.path())?;
    let state = root.path().join("state");
    let processes = ReferenceProcesses::default();
    let original = fs::read(&location.cache_path)?;
    let update = prepare_reference_update(&location, "initial")?;
    install_cache_update(&location, &update, &state, &processes)?;
    let writer = ConcurrentWriter {
        cache: &location.cache_path,
        version: None,
        write_at: 2,
        inspections: Cell::new(0),
    };
    assert!(restore_latest(&location, &state, &writer).is_err());
    assert!(!location.cache_path.try_exists()?);
    restore_latest(&location, &state, &processes)?;
    assert_eq!(fs::read(&location.cache_path)?, original);
    Ok(())
}

#[test]
fn recover_both_sides_of_an_interrupted_cache_exchange() -> Result<()> {
    for exchanged in [false, true] {
        let root = tempfile::tempdir()?;
        let location = create_location(root.path())?;
        let state = root.path().join("state");
        let processes = ReferenceProcesses::default();
        let original = fs::read(&location.cache_path)?;
        let update = prepare_reference_update(&location, "initial")?;
        let first = install_cache_update(&location, &update, &state, &processes)?
            .backup_directory
            .ok_or_else(|| Error::new("Missing initial backup"))?;
        let manifest = first.join("manifest.json");
        let mut record = deadlock_data::read_json(&manifest)?;
        let name = ".cached_hero_builds.reference.tmp";
        record["state"] = "pending".into();
        record["exchange_file"] = name.into();
        let retained = location.cache_path.with_file_name(name);
        if exchanged {
            // The process created the backup link just before the interruption.
            fs::hard_link(first.join("displaced-cache.kv3"), &retained)?;
        } else {
            fs::write(&retained, update.replacement().bytes())?;
            fs::write(&location.cache_path, &original)?;
        }
        atomic_write_json(&manifest, &record)?;
        if exchanged {
            let saved = first.join("displaced-cache.kv3");
            fs::remove_file(&saved)?;
            fs::write(&saved, b"independent data")?;
            assert!(restore_latest(&location, &state, &processes).is_err());
            assert_eq!(fs::read(&saved)?, b"independent data");
            assert_eq!(fs::read(&retained)?, original);
            assert_eq!(deadlock_data::read_json(&manifest)?["state"], "pending");
            fs::remove_file(&saved)?;
            fs::hard_link(&retained, &saved)?;
        }
        let result = restore_latest(&location, &state, &processes);
        assert_eq!(result.is_ok(), exchanged);
        assert_eq!(
            deadlock_data::read_json(&manifest)?["state"],
            if exchanged { "committed" } else { "aborted" }
        );
        assert!(!retained.try_exists()?);
        assert_eq!(fs::read(&location.cache_path)?, original);
    }
    Ok(())
}

#[cfg(unix)]
#[test]
fn reject_unrepresentable_cache_paths_before_a_write() -> Result<()> {
    use std::os::unix::ffi::OsStrExt;
    let root = tempfile::tempdir()?;
    let mut location = create_location(root.path())?;
    let update = prepare_reference_update(&location, "initial")?;
    let state = root.path().join("state");
    let processes = ReferenceProcesses::default();
    let invalid = root.path().join(std::ffi::OsStr::from_bytes(b"x\xff"));
    #[cfg(target_os = "linux")]
    {
        fs::create_dir(&invalid)?;
        let path = invalid.join("cache.kv3");
        fs::rename(&location.cache_path, &path)?;
        location.cache_path = path;
    }
    #[cfg(not(target_os = "linux"))]
    {
        location.cache_path = invalid.join("cache.kv3");
    }
    let error = install_cache_update(&location, &update, &state, &processes)
        .err()
        .ok_or_else(|| Error::new("Accepted an invalid path"))?;
    assert!(error.to_string().contains("UTF-8"));
    assert!(restore_latest(&location, &state, &processes).is_err());
    assert!(!state.try_exists()?);
    #[cfg(target_os = "linux")]
    assert_eq!(
        fs::read(&location.cache_path)?,
        encode_kv3(&create_cache(&create_snapshot())?)?
    );
    Ok(())
}

#[test]
fn distinguish_verified_utf8_paths_from_ambiguous_legacy_paths() -> Result<()> {
    let root = tempfile::tempdir()?;
    let directory = root.path().join("cache-\u{fffd}");
    fs::create_dir(&directory)?;
    let location = create_location(&directory)?;
    let original = fs::read(&location.cache_path)?;
    let state = root.path().join("state");
    let processes = ReferenceProcesses::default();
    let update = prepare_reference_update(&location, "initial")?;
    let backup = install_cache_update(&location, &update, &state, &processes)?
        .backup_directory
        .ok_or_else(|| Error::new("Missing initial backup"))?;
    let manifest = backup.join("manifest.json");
    let record = deadlock_data::read_json(&manifest)?;
    assert_eq!(record["cache_path_encoding"], "utf-8");
    let mut legacy = record.clone();
    legacy
        .as_object_mut()
        .ok_or_else(|| Error::new("Invalid backup manifest"))?
        .remove("cache_path_encoding");
    atomic_write_json(&manifest, &legacy)?;
    let id = backup.file_name().and_then(|name| name.to_str());
    assert!(deadlock_steam::restore_backup(&location, &state, &processes, id).is_err());
    assert_eq!(
        fs::read(&location.cache_path)?,
        update.replacement().bytes()
    );
    atomic_write_json(&manifest, &record)?;
    deadlock_steam::restore_backup(&location, &state, &processes, id)?;
    assert_eq!(fs::read(&location.cache_path)?, original);
    Ok(())
}

#[cfg(unix)]
#[test]
fn preserve_late_writes_through_a_displaced_cache_descriptor() -> Result<()> {
    use std::io::Write;
    for restore in [false, true] {
        let root = tempfile::tempdir()?;
        let location = create_location(root.path())?;
        let state = root.path().join("state");
        let processes = ReferenceProcesses::default();
        let update = prepare_reference_update(&location, "initial")?;
        if restore {
            install_cache_update(&location, &update, &state, &processes)?;
        }
        let before = fs::read(&location.cache_path)?;
        let concurrent = prepare_reference_update(&location, "late write")?;
        let mut writer = fs::File::options().write(true).open(&location.cache_path)?;
        let backup = if restore {
            restore_latest(&location, &state, &processes)?.recovery_backup_directory
        } else {
            install_cache_update(&location, &update, &state, &processes)?.backup_directory
        }
        .ok_or_else(|| Error::new("Missing backup after exchange"))?;
        let installed = fs::read(&location.cache_path)?;
        let record = deadlock_data::read_json(&backup.join("manifest.json"))?;
        let displaced = record["displaced_path"]
            .as_str()
            .ok_or_else(|| Error::new("Missing displaced cache path"))?;
        assert_eq!(
            std::path::Path::new(displaced),
            backup.join("displaced-cache.kv3")
        );
        writer.set_len(0)?;
        writer.write_all(concurrent.replacement().bytes())?;
        writer.sync_all()?;
        assert_eq!(fs::read(displaced)?, concurrent.replacement().bytes());
        assert_eq!(fs::read(backup.join("cached_hero_builds.kv3"))?, before);
        assert_eq!(fs::read(&location.cache_path)?, installed);
    }
    Ok(())
}

#[cfg(unix)]
#[test]
fn reject_a_backup_when_the_recorded_path_now_links_to_another_cache() -> Result<()> {
    use std::os::unix::fs::symlink;
    let root = tempfile::tempdir()?;
    let state = root.path().join("state");
    let location = create_location(root.path())?;
    let processes = ReferenceProcesses::default();
    let update = prepare_reference_update(&location, "initial")?;
    let backup = install_cache_update(&location, &update, &state, &processes)?
        .backup_directory
        .ok_or_else(|| Error::new("Missing backup"))?;
    let manifest = deadlock_steam::BackupManifest::read(&backup)?;
    assert_eq!(
        std::path::Path::new(&manifest.cache_path),
        location.cache_path.canonicalize()?
    );
    assert!(manifest.matches(&location)?);
    let mut other = location.clone();
    other.cache_path = root.path().join("other.kv3");
    fs::rename(&location.cache_path, &other.cache_path)?;
    symlink(&other.cache_path, &location.cache_path)?;
    assert!(!manifest.matches(&other)?);
    assert!(!manifest.matches(&location)?);
    let id = backup.file_name().and_then(|name| name.to_str());
    assert!(deadlock_steam::restore_backup(&other, &state, &processes, id).is_err());
    assert!(restore_latest(&other, &state, &processes).is_err());
    assert_eq!(fs::read(&other.cache_path)?, update.replacement().bytes());
    Ok(())
}

#[cfg(target_os = "linux")]
#[test]
fn keep_the_exchange_file_when_the_backup_is_on_another_device() -> Result<()> {
    use std::os::unix::fs::MetadataExt;
    let root = tempfile::tempdir()?;
    let Ok(state) = tempfile::tempdir_in("/dev/shm") else {
        return Ok(());
    };
    if state.path().metadata()?.dev() == root.path().metadata()?.dev() {
        return Ok(());
    }
    let location = create_location(root.path())?;
    let original = fs::read(&location.cache_path)?;
    let update = prepare_reference_update(&location, "initial")?;
    let processes = ReferenceProcesses::default();
    let backup = install_cache_update(&location, &update, state.path(), &processes)?
        .backup_directory
        .ok_or_else(|| Error::new("Missing backup"))?;
    let record = deadlock_data::read_json(&backup.join("manifest.json"))?;
    let displaced = record["displaced_path"]
        .as_str()
        .ok_or_else(|| Error::new("Missing displaced cache path"))?;
    assert_eq!(
        std::path::Path::new(displaced).parent(),
        location.cache_path.parent()
    );
    assert_eq!(fs::read(displaced)?, original);
    assert_eq!(record["state"], "committed");
    restore_latest(&location, state.path(), &processes)?;
    assert_eq!(fs::read(&location.cache_path)?, original);
    assert_eq!(fs::read(displaced)?, original);
    Ok(())
}
