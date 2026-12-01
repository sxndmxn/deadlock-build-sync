use std::fs;
use std::path::Path;
use std::process::Command;

use deadlock_build_sync::{CATALOG_FILE, write_build_artifacts};
use deadlock_data::{Error, Result, atomic_write_json};
use deadlock_guides::HeroBuildCatalog;
use serde_json::json;

const REFERENCE_CATALOG: &str = include_str!("../../../../tests/fixtures/imbue-catalog.json");

#[test]
fn check_artifact_recovery() -> Result<()> {
    let catalog: HeroBuildCatalog = serde_json::from_str(REFERENCE_CATALOG)?;
    let mut invalid = catalog;
    invalid.heroes.clear();
    for phase in ["prepared", "previous_moved", "installed"] {
        check_interrupted_installation(phase, &invalid)?;
    }
    for installed in [false, true] {
        check_interrupted_creation(installed, &invalid)?;
    }
    Ok(())
}

fn require_write_error(path: &Path, catalog: &HeroBuildCatalog, expected: &str) -> Result<()> {
    match write_build_artifacts(path, catalog) {
        Err(error) if error.to_string().contains(expected) => Ok(()),
        result => Err(Error::new(format!(
            "Artifact write did not return {expected}: {result:?}"
        ))),
    }
}

/// A directory with other files and no catalog is user data. Installation refuses it.
#[test]
fn check_foreign_directory() -> Result<()> {
    let catalog: &HeroBuildCatalog = &serde_json::from_str(REFERENCE_CATALOG)?;
    let root = tempfile::tempdir()?;
    let destination = root.path().join("documents");
    fs::create_dir(&destination)?;
    fs::write(destination.join("notes.txt"), b"user data")?;
    let expected = "has other files and no hero-builds.json";
    require_write_error(&destination, catalog, expected)?;
    let state = root.path().join("state");
    let output = Command::new(env!("CARGO_BIN_EXE_deadlock-build-sync"))
        .args(["build", "--api-base-url", "invalid", "--artifacts"])
        .arg(&destination)
        .env("XDG_STATE_HOME", &state)
        .env_remove("DEADLOCK_BUILD_SYNC_TRACE")
        .output()?;
    if output.status.success()
        || !String::from_utf8_lossy(&output.stderr).contains(expected)
        || state.try_exists()?
    {
        return Err(Error::new(
            "Build did not reject the directory before extraction",
        ));
    }
    if fs::read(destination.join("notes.txt"))? != b"user data" {
        return Err(Error::new(
            "Artifact installation accepted a directory with user data",
        ));
    }
    let empty = root.path().join("empty");
    fs::create_dir(&empty)?;
    write_build_artifacts(&empty, catalog)?;
    Ok(())
}

fn check_interrupted_creation(installed: bool, invalid: &HeroBuildCatalog) -> Result<()> {
    let root = tempfile::tempdir()?;
    let destination = root.path().join("artifacts");
    let retained = root.path().join(".deadlock-artifacts.reference");
    fs::create_dir(&retained)?;
    fs::create_dir(retained.join("new"))?;
    fs::write(retained.join("new/marker"), b"replacement")?;
    fs::write(retained.join("new").join(CATALOG_FILE), REFERENCE_CATALOG)?;
    atomic_write_json(
        &root.path().join(".artifacts.transaction.json"),
        &json!({
            "schema_version": 1, "destination": "artifacts",
            "directory": ".deadlock-artifacts.reference", "had_previous": false,
        }),
    )?;
    if installed {
        fs::rename(retained.join("new"), &destination)?;
    }
    require_write_error(&destination, invalid, "Hero build catalog has no builds")?;
    if destination.try_exists()? != installed
        || retained.try_exists()?
        || root
            .path()
            .join(".artifacts.transaction.json")
            .try_exists()?
    {
        return Err(Error::new(
            "Artifact recovery failed during initial installation",
        ));
    }
    if installed && fs::read(destination.join("marker"))? != b"replacement" {
        return Err(Error::new(
            "Artifact recovery changed the initial installation",
        ));
    }
    Ok(())
}

fn check_interrupted_installation(phase: &str, invalid: &HeroBuildCatalog) -> Result<()> {
    let root = tempfile::tempdir()?;
    let destination = root.path().join("artifacts");
    let retained = root.path().join(".deadlock-artifacts.reference");
    fs::create_dir(&destination)?;
    fs::write(destination.join("marker"), b"previous")?;
    fs::write(destination.join(CATALOG_FILE), REFERENCE_CATALOG)?;
    fs::create_dir(&retained)?;
    fs::create_dir(retained.join("new"))?;
    fs::write(retained.join("new/marker"), b"replacement")?;
    fs::write(retained.join("new").join(CATALOG_FILE), REFERENCE_CATALOG)?;
    atomic_write_json(
        &root.path().join(".artifacts.transaction.json"),
        &json!({
            "schema_version": 1, "destination": "artifacts",
            "directory": ".deadlock-artifacts.reference", "had_previous": true,
        }),
    )?;
    if phase != "prepared" {
        fs::rename(&destination, retained.join("previous"))?;
    }
    if phase == "installed" {
        fs::rename(retained.join("new"), &destination)?;
    }
    require_write_error(&destination, invalid, "Hero build catalog has no builds")?;
    let expected = if phase == "installed" {
        b"replacement".as_slice()
    } else {
        b"previous".as_slice()
    };
    if fs::read(destination.join("marker"))? != expected
        || retained.try_exists()?
        || root
            .path()
            .join(".artifacts.transaction.json")
            .try_exists()?
    {
        return Err(Error::new(format!(
            "Artifact recovery failed at phase {phase}"
        )));
    }
    require_write_error(&destination, invalid, "Hero build catalog has no builds")
}

#[test]
fn check_artifact_lock() -> Result<()> {
    let catalog: &HeroBuildCatalog = &serde_json::from_str(REFERENCE_CATALOG)?;
    let root = tempfile::tempdir()?;
    let destination = root.path().join("artifacts");
    let lock = fs::File::create_new(root.path().join(".artifacts.lock"))?;
    lock.try_lock()
        .map_err(|error| Error::new(error.to_string()))?;
    require_write_error(&destination, catalog, "Cannot lock the artifact directory")?;
    lock.unlock()?;
    write_build_artifacts(&destination, catalog)
}

#[test]
fn check_invalid_journal() -> Result<()> {
    let catalog: &HeroBuildCatalog = &serde_json::from_str(REFERENCE_CATALOG)?;
    let root = tempfile::tempdir()?;
    let destination = root.path().join("artifacts");
    let journal = root.path().join(".artifacts.transaction.json");
    atomic_write_json(
        &journal,
        &json!({
            "schema_version": 1, "destination": "artifacts",
            "directory": "../outside", "had_previous": true,
        }),
    )?;
    require_write_error(&destination, catalog, "invalid identity")?;
    if !journal.try_exists()? {
        return Err(Error::new(
            "Artifact recovery accepted an invalid directory identity",
        ));
    }
    Ok(())
}

#[test]
fn check_destination_identity() -> Result<()> {
    let catalog: &HeroBuildCatalog = &serde_json::from_str(REFERENCE_CATALOG)?;
    let root = tempfile::tempdir()?;
    let name = ".deadlock-artifacts.reference";
    let destination = root.path().join(name);
    fs::create_dir(&destination)?;
    fs::write(destination.join("marker"), b"previous")?;
    atomic_write_json(
        &root.path().join(format!(".{name}.transaction.json")),
        &json!({
            "schema_version": 1, "destination": name,
            "directory": name, "had_previous": true,
        }),
    )?;
    require_write_error(&destination, catalog, "invalid identity")?;
    if fs::read(destination.join("marker"))? != b"previous" {
        return Err(Error::new(
            "Artifact recovery accepted the destination as a recovery directory",
        ));
    }
    Ok(())
}

#[test]
fn check_previous_directory_state() -> Result<()> {
    let catalog: &HeroBuildCatalog = &serde_json::from_str(REFERENCE_CATALOG)?;
    let root = tempfile::tempdir()?;
    let destination = root.path().join("artifacts");
    let retained = root.path().join(".deadlock-artifacts.reference");
    let previous = retained.join("previous");
    fs::create_dir_all(&previous)?;
    fs::write(previous.join("marker"), b"previous")?;
    let journal = root.path().join(".artifacts.transaction.json");
    atomic_write_json(
        &journal,
        &json!({
            "schema_version": 1, "destination": "artifacts",
            "directory": ".deadlock-artifacts.reference", "had_previous": false,
        }),
    )?;
    require_write_error(&destination, catalog, "contradicts the previous directory")?;
    if !journal.try_exists()? || fs::read(previous.join("marker"))? != b"previous" {
        return Err(Error::new(
            "Artifact recovery removed a previous directory with an invalid journal",
        ));
    }
    Ok(())
}

#[test]
fn check_complete_installation() -> Result<()> {
    let catalog: &HeroBuildCatalog = &serde_json::from_str(REFERENCE_CATALOG)?;
    let root = tempfile::tempdir()?;
    let destination = root.path().join("artifacts");
    fs::create_dir(&destination)?;
    fs::write(destination.join(CATALOG_FILE), b"previous")?;
    fs::write(destination.join("obsolete"), b"obsolete")?;
    write_build_artifacts(&destination, catalog)?;
    if HeroBuildCatalog::read(&destination.join(CATALOG_FILE))? != *catalog
        || destination.join("obsolete").try_exists()?
    {
        return Err(Error::new(
            "Artifact installation did not replace the complete directory",
        ));
    }
    Ok(())
}
