use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};

use deadlock_data::{Error, Result, sha256};
use tempfile::NamedTempFile;

use crate::binary_reader::MAX_BINARY_BYTES;
use crate::cache_backup::{
    EXCHANGE_PREFIX, complete_exchange, create_backup, reconcile_backups, record_exchange,
    record_outcome, require_utf8_path, verify_cache_digest,
};
use crate::cache_files::{read_limited, sync_directory};
use crate::cache_location::CacheLocation;
use crate::cache_plan::CacheUpdate;
use crate::cache_read::read_cache;
use crate::process_check::ProcessInspection;

#[derive(Debug)]
pub struct InstallResult {
    pub cache_path: PathBuf,
    pub backup_directory: Option<PathBuf>,
    pub created: usize,
    pub updated: usize,
    pub removed: usize,
    pub changed: bool,
}

/// Installs a prepared replacement after process, backup, and preservation checks.
///
/// # Errors
/// Returns an error when the cache changed, Deadlock is running, or installation fails.
pub fn install_cache_update(
    location: &CacheLocation,
    update: &CacheUpdate,
    state_directory: &Path,
    processes: &impl ProcessInspection,
) -> Result<InstallResult> {
    processes.require_stopped()?;
    if update.account_id != location.account_id {
        return Err(Error::new(
            "Cache update account does not match the destination",
        ));
    }
    let _lock = lock_cache(location, state_directory)?;
    verify_cache_digest(&location.cache_path, &update.original_fingerprint)?;
    let changed = update.original_bytes != update.replacement.bytes();
    let backup_directory = if changed {
        let mut details = update.manifest.clone();
        details["operation"] = "install".into();
        details["replacement_sha256"] = sha256(update.replacement.bytes()).into();
        let backup = create_backup(location, &update.original_bytes, state_directory, &details)?;
        replace_cache(
            location,
            Some((&update.original_fingerprint, &backup)),
            update.replacement.bytes(),
            processes,
        )?;
        Some(backup)
    } else {
        None
    };
    Ok(InstallResult {
        cache_path: location.cache_path.clone(),
        backup_directory,
        created: update.created,
        updated: update.updated,
        removed: update.removed,
        changed,
    })
}

pub fn lock_cache(location: &CacheLocation, state_directory: &Path) -> Result<File> {
    require_utf8_path(&location.cache_path)?;
    require_utf8_path(state_directory)?;
    let parent = state_directory.join("locks");
    fs::create_dir_all(&parent)?;
    let file = File::options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(parent.join(format!("{}.lock", location.account_id)))?;
    file.try_lock()
        .map_err(|error| Error::new(format!("Cannot lock the Steam cache: {error}")))?;
    reconcile_backups(location, state_directory)?;
    Ok(file)
}

/// An existing cache always has a backup and a digest. A missing cache permits creation only.
pub fn replace_cache(
    location: &CacheLocation,
    original: Option<(&str, &Path)>,
    bytes: &[u8],
    processes: &impl ProcessInspection,
) -> Result<()> {
    let cache = &location.cache_path;
    let Some((expected, backup)) = original else {
        let temporary = stage_cache(cache, bytes, false)?;
        processes.require_stopped()?;
        temporary
            .persist_noclobber(cache)
            .map_err(|error| Error::from(error.error))?;
        return verify_installation(cache, bytes);
    };

    // Only a successful exchange can put user data at the temporary path.
    let displaced = exchange_cache(cache, expected, backup, bytes, processes).map_err(|error| {
        let failure = error.context(format!(
            "Cache replacement cancelled. Backup in {}",
            backup.display()
        ));
        match record_outcome(backup, "aborted") {
            Ok(()) => failure,
            Err(record) => failure.context(format!("Cannot record cancellation. {record}")),
        }
    })?;
    let finish = || -> Result<()> {
        verify_installation(cache, bytes)?;
        complete_exchange(backup, expected, &displaced, expected, "committed")
    };
    finish().map_err(|error| {
        error.context(format!(
            "Check the cache {}, the exchange file {} and the backup {}",
            cache.display(),
            displaced.display(),
            backup.display()
        ))
    })
}

fn stage_cache(cache: &Path, bytes: &[u8], existing: bool) -> Result<NamedTempFile> {
    let mut temporary = tempfile::Builder::new()
        .prefix(EXCHANGE_PREFIX)
        .suffix(".tmp")
        .tempfile_in(cache_parent(cache)?)?;
    if existing {
        temporary
            .as_file()
            .set_permissions(fs::metadata(cache)?.permissions())?;
    }
    temporary.write_all(bytes)?;
    temporary.flush()?;
    temporary.as_file().sync_all()?;
    if read_cache(temporary.path())?.bytes() != bytes {
        return Err(Error::new(
            "Temporary Steam cache differs from the prepared replacement",
        ));
    }
    Ok(temporary)
}

fn exchange_cache(
    cache: &Path,
    expected: &str,
    backup: &Path,
    bytes: &[u8],
    processes: &impl ProcessInspection,
) -> Result<PathBuf> {
    let temporary = stage_cache(cache, bytes, true)?;
    sync_directory(cache_parent(cache)?)?;
    processes.require_stopped()?;
    verify_cache_digest(cache, expected)?;
    // The cache can be large. Check the game again after the file read.
    processes.require_stopped()?;
    record_exchange(backup, temporary.path())?;
    // Disable automatic removal before the exchange can put the old cache at this path.
    let (_, path) = temporary.keep().map_err(|error| Error::from(error.error))?;
    if let Err(error) = exchange_files(&path, cache) {
        if read_limited(&path, MAX_BINARY_BYTES).is_ok_and(|staged| staged == bytes) {
            let _ = fs::remove_file(&path);
        }
        return Err(error);
    }
    Ok(path)
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn exchange_files(staged: &Path, cache: &Path) -> Result<()> {
    use rustix::fs::{CWD, RenameFlags, renameat_with};
    renameat_with(CWD, staged, CWD, cache, RenameFlags::EXCHANGE).map_err(|error| {
        Error::new(format!(
            "Cannot exchange Steam cache files atomically. {error}"
        ))
    })
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn exchange_files(_staged: &Path, _cache: &Path) -> Result<()> {
    Err(Error::new(
        "This system does not support atomic Steam cache exchange",
    ))
}

fn verify_installation(cache: &Path, bytes: &[u8]) -> Result<()> {
    sync_directory(cache_parent(cache)?)?;
    if read_cache(cache)?.bytes() != bytes {
        return Err(Error::new(
            "Installed Steam cache differs from the validated replacement",
        ));
    }
    Ok(())
}

fn cache_parent(cache: &Path) -> Result<&Path> {
    cache
        .parent()
        .ok_or_else(|| Error::new("Steam cache path has no parent directory"))
}
