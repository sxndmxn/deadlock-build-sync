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
    let mut manifest = json!({"account_id":7,"cache_path":location.cache_path,"created_at":"2026-01-01T00:00:00Z"});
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
    let backups = backup_directory(&state, &location);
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
