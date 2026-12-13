use std::fs;
use std::path::{Path, PathBuf};

use chrono::{DateTime, Utc};
use deadlock_data::{Error, Result, sha256, validate_sha256};
use serde_json::json;

use crate::binary_reader::MAX_BINARY_BYTES;
use crate::cache_backup::{BackupManifest, backup_directory, create_backup, is_complete_backup};
use crate::cache_files::read_limited;
use crate::cache_location::{CACHE_FILENAME, CacheLocation};
use crate::cache_read::read_cache;
use crate::cache_transaction::{lock_cache, replace_cache};
use crate::process_check::ProcessInspection;

#[derive(Debug)]
pub struct RestoreResult {
    pub cache_path: PathBuf,
    pub source_directory: PathBuf,
    pub recovery_backup_directory: Option<PathBuf>,
}

/// Restores the latest complete backup and first backs up the current cache.
///
/// # Errors
/// Returns an error when no valid backup exists, ownership differs, or a guarded write fails.
pub fn restore_latest(
    location: &CacheLocation,
    state_directory: &Path,
    processes: &impl ProcessInspection,
) -> Result<RestoreResult> {
    restore_backup(location, state_directory, processes, None)
}

/// Restore a specified backup or the latest committed installation.
///
/// # Errors
/// Returns an error when the backup or the replacement fails validation.
pub fn restore_backup(
    location: &CacheLocation,
    state_directory: &Path,
    processes: &impl ProcessInspection,
    backup_id: Option<&str>,
) -> Result<RestoreResult> {
    processes.require_stopped()?;
    let _lock = lock_cache(location, state_directory)?;
    let (source_directory, source) = latest_backup(location, state_directory, backup_id)?;
    let original = if location.cache_path.try_exists()? {
        Some(read_limited(&location.cache_path, MAX_BINARY_BYTES)?)
    } else {
        None
    };
    if original.as_deref() == Some(source.bytes()) {
        return Ok(RestoreResult {
            cache_path: location.cache_path.clone(),
            source_directory,
            recovery_backup_directory: None,
        });
    }
    let details = json!({
        "operation": "restore",
        "replacement_sha256": source.fingerprint(),
        "source_directory": source_directory,
    });
    let recovery_backup_directory = original
        .as_deref()
        .map(|bytes| create_backup(location, bytes, state_directory, &details))
        .transpose()?;
    let fingerprint = original.as_deref().map(sha256);
    replace_cache(
        location,
        fingerprint
            .as_deref()
            .zip(recovery_backup_directory.as_deref()),
        source.bytes(),
        processes,
    )?;
    Ok(RestoreResult {
        cache_path: location.cache_path.clone(),
        source_directory,
        recovery_backup_directory,
    })
}

/// Returns the complete backup of this destination with the latest creation time.
fn latest_backup(
    location: &CacheLocation,
    state_directory: &Path,
    backup_id: Option<&str>,
) -> Result<(PathBuf, crate::SteamCache)> {
    if let Some(id) = backup_id
        && Path::new(id).file_name().and_then(|n| n.to_str()) != Some(id)
    {
        return Err(Error::new("Specify one backup directory name"));
    }
    let parent = backup_directory(state_directory, location);
    let mut candidates = Vec::new();
    for entry in fs::read_dir(parent)? {
        let path = entry?.path();
        if backup_id.is_some_and(|id| path.file_name() != Some(id.as_ref())) {
            continue;
        }
        if !is_complete_backup(&path) {
            eprintln!("Skipping incomplete backup {}", path.display());
            continue;
        }
        let candidate = || -> Result<_> {
            let manifest = BackupManifest::read(&path)?;
            let operation = manifest
                .details
                .get("operation")
                .and_then(serde_json::Value::as_str);
            let state = manifest
                .details
                .get("state")
                .and_then(serde_json::Value::as_str);
            let eligible = if backup_id.is_some() {
                matches!(
                    operation,
                    None | Some("install" | "restore" | "automatic_recovery")
                ) && matches!(state, None | Some("aborted" | "committed"))
            } else {
                operation == Some("install") && state == Some("committed")
            };
            if !eligible || !manifest.matches(location)? {
                return Ok(None);
            }
            let created = DateTime::parse_from_rfc3339(&manifest.created_at)
                .map_err(|error| Error::new(format!("Invalid backup creation time: {error}")))?;
            validate_sha256(&manifest.cache_sha256, "Backup cache")?;
            Ok(Some((
                created.with_timezone(&Utc),
                path.clone(),
                manifest.cache_sha256,
            )))
        };
        match candidate() {
            Ok(Some(entry)) => candidates.push(entry),
            Ok(None) => (),
            Err(error) => eprintln!("Skipping invalid backup {}: {error}", path.display()),
        }
    }
    candidates.sort_unstable();
    for (_, path, hash) in candidates.into_iter().rev() {
        match read_cache(&path.join(CACHE_FILENAME)) {
            Ok(cache) if cache.fingerprint() == hash => return Ok((path, cache)),
            Ok(_) => eprintln!(
                "Skipping backup with incorrect fingerprint: {}",
                path.display()
            ),
            Err(error) => eprintln!("Skipping invalid backup {}: {error}", path.display()),
        }
    }
    Err(Error::new(
        "No valid installation backup exists for this destination",
    ))
}
