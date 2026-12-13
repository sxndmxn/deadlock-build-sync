use std::fs;
use std::path::Path;
use std::process::Command;

use deadlock_build_sync::write_build_artifacts;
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
    write_build_artifacts(
        &retained.join("new"),
        &serde_json::from_str(REFERENCE_CATALOG)?,
    )?;
    fs::remove_file(retained.join(".new.lock"))?;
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
    if installed && !destination.join("artifact-sha256.json").is_file() {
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
    write_build_artifacts(&destination, &serde_json::from_str(REFERENCE_CATALOG)?)?;
    fs::remove_file(destination.join("artifact-sha256.json"))?;
    fs::create_dir(&retained)?;
    write_build_artifacts(
        &retained.join("new"),
        &serde_json::from_str(REFERENCE_CATALOG)?,
    )?;
    fs::remove_file(retained.join(".new.lock"))?;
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
    if destination.join("artifact-sha256.json").is_file() != (phase == "installed")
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
    write_build_artifacts(&destination, catalog)?;
    write_build_artifacts(&destination, catalog)?;
    let guide = fs::read_dir(destination.join("builds"))?
        .next()
        .ok_or_else(|| Error::new("Missing guide"))??
        .path();
    fs::write(&guide, b"edited")?;
    fs::write(destination.join("obsolete"), b"preserve")?;
    fs::write(destination.join("builds/extra"), b"preserve")?;
    require_write_error(&destination, catalog, "obsolete")?;
    require_write_error(&destination, catalog, "builds/extra")?;
    require_write_error(&destination, catalog, &guide.display().to_string())?;
    assert_eq!(fs::read(&guide)?, b"edited");
    assert_eq!(fs::read(destination.join("obsolete"))?, b"preserve");
    Ok(())
}

#[cfg(unix)]
#[test]
fn preserve_symbolic_links_and_invalid_catalogs() -> Result<()> {
    let root = tempfile::tempdir()?;
    let path = root.path().join("artifacts");
    let catalog = serde_json::from_str(REFERENCE_CATALOG)?;
    write_build_artifacts(&path, &catalog)?;
    let link = path.join("builds/link");
    std::os::unix::fs::symlink(root.path(), &link)?;
    require_write_error(&path, &catalog, "builds/link")?;
    assert!(link.is_symlink());
    fs::remove_file(link)?;
    fs::write(path.join("hero-builds.json"), b"invalid")?;
    require_write_error(&path, &catalog, "hero-builds.json")?;
    assert_eq!(fs::read(path.join("hero-builds.json"))?, b"invalid");
    Ok(())
}

#[test]
fn preserve_both_artifact_sets_when_the_destination_reappears() -> Result<()> {
    let root = tempfile::tempdir()?;
    let destination = root.path().join("artifacts");
    let retained = root.path().join(".deadlock-artifacts.reference");
    let journal = root.path().join(".artifacts.transaction.json");
    let previous = retained.join("previous");
    let staged = retained.join("new");
    let catalog = serde_json::from_str(REFERENCE_CATALOG)?;
    write_build_artifacts(&destination, &catalog)?;
    fs::create_dir(&retained)?;
    fs::rename(&destination, &previous)?;
    write_build_artifacts(&staged, &catalog)?;
    fs::remove_file(retained.join(".new.lock"))?;
    fs::create_dir(&destination)?;
    let digest = deadlock_data::file_sha256(&staged.join("hero-builds.json"))?;
    for version in [1, 2] {
        atomic_write_json(
            &journal,
            &json!({
                "schema_version": version, "destination": "artifacts", "had_previous": true,
                "directory": ".deadlock-artifacts.reference",
                "catalog_sha256": digest, "previous_sha256": digest
            }),
        )?;
        let (code, report) = deadlock_build_sync::build_freshness_report(
            &destination,
            "http://127.0.0.1:1",
            Err(Error::new("No temporary cache")),
        )?;
        assert_eq!(code, 1);
        for path in [&previous, &staged] {
            assert!(
                report["stages"][0]["detail"]
                    .as_str()
                    .is_some_and(|detail| detail.contains(&path.display().to_string()))
            );
            assert!(path.join("hero-builds.json").is_file());
        }
        assert!(journal.is_file());
        assert!(fs::read_dir(&destination)?.next().is_none());
    }
    fs::remove_dir(&destination)?;
    fs::rename(&staged, &destination)?;
    let path = destination.join("hero-builds.json");
    let bytes = fs::read(&path)?;
    let mut changed = bytes.clone();
    changed.push(b' ');
    fs::write(&path, &changed)?;
    require_write_error(&destination, &catalog, "Cannot verify artifact recovery")?;
    assert_eq!(fs::read(&path)?, changed);
    assert!(previous.join("hero-builds.json").is_file());
    fs::write(&path, bytes)?;
    write_build_artifacts(&destination, &catalog)?;
    assert!(!retained.try_exists()?);
    Ok(())
}

#[cfg(unix)]
#[test]
fn reject_existing_and_broken_artifact_links_before_generation() -> Result<()> {
    let root = tempfile::tempdir()?;
    let catalog = serde_json::from_str(REFERENCE_CATALOG)?;
    let link = root.path().join("artifacts");
    let target = root.path().join("archive");
    std::os::unix::fs::symlink(&target, &link)?;
    for exists in [false, true] {
        if exists {
            write_build_artifacts(&target, &catalog)?;
        }
        require_write_error(&link.join(""), &catalog, "symbolic link")?;
        let state = root.path().join("state");
        let output = Command::new(env!("CARGO_BIN_EXE_deadlock-build-sync"))
            .args(["build", "--api-base-url", "invalid", "--artifacts"])
            .arg(&link)
            .env("XDG_STATE_HOME", &state)
            .env_remove("DEADLOCK_BUILD_SYNC_TRACE")
            .output()?;
        assert!(!output.status.success());
        let message = String::from_utf8_lossy(&output.stderr);
        assert!(message.contains("symbolic link"));
        for path in [&link, &target] {
            assert!(message.contains(&path.display().to_string()));
        }
        assert!(link.is_symlink());
        assert_eq!(target.join("hero-builds.json").is_file(), exists);
        assert!(!state.try_exists()?);
    }
    Ok(())
}

#[test]
fn replace_unchanged_guides_from_the_previous_renderer() -> Result<()> {
    let catalog: HeroBuildCatalog = serde_json::from_str(REFERENCE_CATALOG)?;
    let root = tempfile::tempdir()?;
    let path = root.path().join("artifacts");
    write_build_artifacts(&path, &catalog)?;
    let guide = path.join("builds/reference-hero.md");
    let old = catalog.render_legacy_build_markdown(&catalog.heroes[0])?;
    fs::write(&guide, old)?;
    fs::remove_file(path.join("artifact-sha256.json"))?;
    write_build_artifacts(&path, &catalog)?;
    assert!(fs::read_to_string(&guide)?.contains("unavailable"));
    Ok(())
}
