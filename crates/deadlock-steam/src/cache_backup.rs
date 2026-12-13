//! Backups of the Steam cache: one directory for each write, under the state directory.

use std::fs::{self, File};
use std::io::{ErrorKind, Write};
#[cfg(unix)]
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

use chrono::Utc;
use deadlock_data::{Error, Result, atomic_write_json, read_json, sha256};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::binary_reader::MAX_BINARY_BYTES;
use crate::cache_files::{read_limited, sync_directory};
use crate::cache_location::{CACHE_FILENAME, CacheLocation, REMOTE_CACHE_FILENAME};

const MANIFEST_FILENAME: &str = "manifest.json";
#[cfg(unix)]
const DISPLACED_FILENAME: &str = "displaced-cache.kv3";
pub const EXCHANGE_PREFIX: &str = ".cached_hero_builds.";

/// Returns the directory that holds the backups of one account's cache.
#[must_use]
pub fn backup_directory(state_directory: &Path, location: &CacheLocation) -> PathBuf {
    state_directory
        .join("backups")
        .join(location.account_id.to_string())
}

/// `manifest.json` of one backup: the source of the bytes and the operation that made it.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct BackupManifest {
    pub account_id: u32,
    pub cache_path: String,
    pub created_at: String,
    pub cache_sha256: String,
    /// The fingerprint of `remotecache.vdf`, when Steam Cloud had one.
    pub remote_cache_sha256: Option<String>,
    /// The operation details: the installed builds, or the restore source.
    #[serde(flatten)]
    pub details: Map<String, Value>,
}

impl BackupManifest {
    /// # Errors
    /// Returns an error when the manifest is missing or malformed.
    pub fn read(directory: &Path) -> Result<Self> {
        serde_json::from_value(read_json(&directory.join(MANIFEST_FILENAME))?)
            .map_err(|error| Error::new(format!("Malformed backup manifest: {error}")))
    }

    /// Returns true when the backup came from this account and cache path.
    ///
    /// # Errors
    /// Returns an error when a path cannot be resolved.
    pub fn matches(&self, location: &CacheLocation) -> Result<bool> {
        if self.account_id != location.account_id {
            return Ok(false);
        }
        // Older records could replace invalid bytes with U+FFFD.
        if self.cache_path.contains(char::REPLACEMENT_CHARACTER)
            && self
                .details
                .get("cache_path_encoding")
                .and_then(Value::as_str)
                != Some("utf-8")
        {
            return Err(Error::new(
                "The old backup has an ambiguous cache path. Verify the original path before recovery",
            ));
        }
        // The original path can now be a symbolic link to another Steam installation.
        let recorded = Path::new(&self.cache_path);
        Ok(recorded.is_absolute() && recorded == resolve_cache_path(&location.cache_path)?)
    }
}

/// Returns true when the directory holds a cache file and a manifest.
#[must_use]
pub fn is_complete_backup(directory: &Path) -> bool {
    directory.symlink_metadata().is_ok_and(|meta| meta.is_dir())
        && [CACHE_FILENAME, MANIFEST_FILENAME].iter().all(|name| {
            directory
                .join(name)
                .symlink_metadata()
                .is_ok_and(|meta| meta.is_file())
        })
}

pub fn create_backup(
    location: &CacheLocation,
    original: &[u8],
    state_directory: &Path,
    details: &Value,
) -> Result<PathBuf> {
    let resolved = resolve_cache_path(&location.cache_path)?;
    let cache_path = require_utf8_path(&resolved)?;
    let timestamp = Utc::now();
    let parent = backup_directory(state_directory, location);
    private_directory().recursive(true).create(&parent)?;
    let directory = unique_directory(&parent, &timestamp.format("%Y%m%dT%H%M%SZ").to_string())?;
    write_backup_file(&directory.join(CACHE_FILENAME), original)?;
    // Steam Cloud keeps the cache fingerprint in remotecache.vdf. The copy records that state.
    let remote_path = location.remote_cache_path();
    let remote_cache_sha256 = if remote_path.try_exists()? {
        let bytes = read_limited(&remote_path, MAX_BINARY_BYTES)?;
        write_backup_file(&directory.join(REMOTE_CACHE_FILENAME), &bytes)?;
        Some(sha256(&bytes))
    } else {
        None
    };
    let mut manifest = BackupManifest {
        account_id: location.account_id,
        cache_path: cache_path.into(),
        created_at: timestamp.to_rfc3339(),
        cache_sha256: sha256(original),
        remote_cache_sha256,
        details: details
            .as_object()
            .cloned()
            .ok_or_else(|| Error::new("Backup details must be a JSON object"))?,
    };
    manifest
        .details
        .insert("cache_path_encoding".into(), "utf-8".into());
    manifest.details.insert("state".into(), "prepared".into());
    atomic_write_json(
        &directory.join(MANIFEST_FILENAME),
        &serde_json::to_value(manifest)?,
    )?;
    sync_directory(&directory)?;
    sync_directory(&parent)?;
    Ok(directory)
}

pub fn require_utf8_path(path: &Path) -> Result<&str> {
    path.to_str().ok_or_else(|| {
        Error::new("The cache and state paths must use UTF-8 for backup and restore")
    })
}

fn unique_directory(parent: &Path, timestamp: &str) -> Result<PathBuf> {
    for suffix in 0..10_000 {
        let name = if suffix == 0 {
            timestamp.to_owned()
        } else {
            format!("{timestamp}-{suffix}")
        };
        let candidate = parent.join(name);
        match private_directory().create(&candidate) {
            Ok(()) => return Ok(candidate),
            Err(error) if error.kind() == ErrorKind::AlreadyExists => (),
            Err(error) => return Err(error.into()),
        }
    }
    Err(Error::new("Cannot allocate a unique backup directory"))
}

fn write_backup_file(path: &Path, bytes: &[u8]) -> Result<()> {
    let mut options = File::options();
    #[cfg(unix)]
    options.mode(0o600);
    let mut file = options.write(true).create_new(true).open(path)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    if read_limited(path, MAX_BINARY_BYTES)? != bytes {
        return Err(Error::new("Backup bytes do not match the source"));
    }
    Ok(())
}

pub fn resolve_cache_path(path: &Path) -> Result<PathBuf> {
    match path.canonicalize() {
        Ok(path) => Ok(path),
        Err(error) if error.kind() == ErrorKind::NotFound => {
            let name = path
                .file_name()
                .ok_or_else(|| Error::new("Cache path requires a file name"))?;
            let parent = path
                .parent()
                .ok_or_else(|| Error::new("Cache path requires a parent directory"))?;
            Ok(parent.canonicalize()?.join(name))
        }
        Err(error) => Err(error.into()),
    }
}

fn private_directory() -> fs::DirBuilder {
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    builder.mode(0o700);
    builder
}

pub fn record_outcome(directory: &Path, outcome: &str) -> Result<()> {
    save_outcome(directory, outcome, None)
}

fn save_outcome(directory: &Path, outcome: &str, displaced: Option<&Path>) -> Result<()> {
    let path = directory.join(MANIFEST_FILENAME);
    let mut record = read_json(&path)?;
    record["state"] = outcome.into();
    if let Some(fields) = record.as_object_mut() {
        fields.remove("exchange_file");
        fields.remove("displaced_path");
    }
    if let Some(displaced) = displaced {
        record["displaced_path"] = require_utf8_path(&std::path::absolute(displaced)?)?.into();
    }
    atomic_write_json(&path, &record)
}

pub fn record_exchange(directory: &Path, temporary: &Path) -> Result<()> {
    let path = directory.join(MANIFEST_FILENAME);
    let mut record = read_json(&path)?;
    let name = temporary
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| Error::new("The cache exchange file has no valid name"))?;
    record["exchange_file"] = name.into();
    record["state"] = "pending".into();
    atomic_write_json(&path, &record)
}

pub fn reconcile_backups(location: &CacheLocation, state: &Path) -> Result<()> {
    let root = backup_directory(state, location);
    if !root.try_exists()? {
        return Ok(());
    }
    for entry in fs::read_dir(root)? {
        let path = entry?.path();
        if !is_complete_backup(&path) {
            continue;
        }
        let Ok(manifest) = BackupManifest::read(&path) else {
            continue;
        };
        let status = manifest.details.get("state").and_then(Value::as_str);
        if !matches!(status, Some("prepared" | "pending")) || !manifest.matches(location)? {
            continue;
        }
        if status == Some("prepared") {
            record_outcome(&path, "aborted")?;
            continue;
        }
        if let Some(file) = manifest.details.get("exchange_file") {
            let exchange = exchange_path(location, file)?;
            reconcile_exchange(location, &path, &manifest, &exchange).map_err(|error| {
                error.context(format!(
                    "Check the cache {}, the exchange file {} and the backup {}",
                    location.cache_path.display(),
                    exchange.display(),
                    path.display()
                ))
            })?;
            continue;
        }
        let current = sha256(&read_limited(&location.cache_path, MAX_BINARY_BYTES)?);
        let replacement = manifest
            .details
            .get("replacement_sha256")
            .and_then(Value::as_str);
        let outcome = if current == manifest.cache_sha256 {
            "aborted"
        } else if Some(current.as_str()) == replacement {
            "committed"
        } else {
            return Err(Error::new(format!(
                "Cannot verify the interrupted replacement in {}",
                path.display()
            )));
        };
        record_outcome(&path, outcome)?;
    }
    Ok(())
}

fn exchange_path(location: &CacheLocation, file: &Value) -> Result<PathBuf> {
    let name = file
        .as_str()
        .filter(|name| {
            name.starts_with(EXCHANGE_PREFIX)
                && Path::new(name)
                    .extension()
                    .is_some_and(|part| part == "tmp")
                && Path::new(name).file_name().and_then(|part| part.to_str()) == Some(*name)
        })
        .ok_or_else(|| Error::new("Invalid cache exchange file name"))?;
    let path = location.cache_path.with_file_name(name);
    if path == location.cache_path {
        return Err(Error::new("The exchange file cannot be the cache"));
    }
    Ok(path)
}

pub fn verify_cache_digest(path: &Path, expected: &str) -> Result<()> {
    if !path.symlink_metadata()?.is_file()
        || sha256(&read_limited(path, MAX_BINARY_BYTES)?) != expected
    {
        return Err(Error::new(format!(
            "Cache file {} differs from its recorded digest",
            path.display()
        )));
    }
    Ok(())
}

fn reconcile_exchange(
    location: &CacheLocation,
    directory: &Path,
    manifest: &BackupManifest,
    exchange: &Path,
) -> Result<()> {
    let expected = manifest
        .details
        .get("replacement_sha256")
        .and_then(Value::as_str)
        .ok_or_else(|| Error::new("Missing replacement digest"))?;
    if expected == manifest.cache_sha256 || !location.cache_path.symlink_metadata()?.is_file() {
        return Err(Error::new(
            "Cannot identify both files of the interrupted cache exchange",
        ));
    }
    let current = sha256(&read_limited(&location.cache_path, MAX_BINARY_BYTES)?);
    let (other, outcome) = if current == manifest.cache_sha256 {
        (expected, "aborted")
    } else if current == expected {
        (manifest.cache_sha256.as_str(), "committed")
    } else {
        return Err(Error::new("Cannot verify the interrupted cache exchange"));
    };
    sync_directory(
        exchange
            .parent()
            .ok_or_else(|| Error::new("Missing cache parent"))?,
    )?;
    complete_exchange(directory, &manifest.cache_sha256, exchange, other, outcome)
}

/// Another process can still write through an open descriptor for the displaced file.
/// Keep the inode separate from the verified copy that restore uses.
#[cfg(unix)]
fn retain_displaced_file(directory: &Path, exchange: &Path) -> Result<PathBuf> {
    let retained = directory.join(DISPLACED_FILENAME);
    let original = File::open(exchange)?;
    match fs::hard_link(exchange, &retained) {
        Ok(()) => (),
        // Recovery can start after the link succeeds and before the manifest changes.
        Err(error) if error.kind() == ErrorKind::AlreadyExists => (),
        Err(error) => {
            eprintln!(
                "Warning: Cannot link the displaced cache. {error}. Keep the file at {}",
                exchange.display()
            );
            return Ok(exchange.to_path_buf());
        }
    }
    let source = original.metadata()?;
    verify_link(&source, &retained)?;
    // Keep permissions unchanged if the original cache has other hard links.
    if source.nlink() == 2 {
        original.set_permissions(fs::Permissions::from_mode(0o600))?;
    }
    original.sync_all()?;
    sync_directory(directory)?;
    Ok(retained)
}

#[cfg(unix)]
fn verify_link(source: &fs::Metadata, path: &Path) -> Result<()> {
    let link = path.symlink_metadata()?;
    if !link.is_file() || source.dev() != link.dev() || source.ino() != link.ino() {
        return Err(Error::new(format!(
            "A different file occupies the cache recovery path {}",
            path.display()
        )));
    }
    Ok(())
}

#[cfg(not(unix))]
fn retain_displaced_file(_directory: &Path, exchange: &Path) -> Result<PathBuf> {
    Ok(exchange.to_path_buf())
}

/// Check both copies before removal. Keep the original inode after a successful exchange.
pub fn complete_exchange(
    directory: &Path,
    original_digest: &str,
    exchange: &Path,
    exchange_digest: &str,
    outcome: &str,
) -> Result<()> {
    let parent = exchange
        .parent()
        .ok_or_else(|| Error::new("Missing cache parent"))?;
    verify_cache_digest(&directory.join(CACHE_FILENAME), original_digest)?;
    verify_cache_digest(exchange, exchange_digest)?;
    if outcome == "committed" {
        let retained = retain_displaced_file(directory, exchange)?;
        save_outcome(directory, outcome, Some(&retained))?;
        if retained == exchange {
            return Ok(());
        }
        #[cfg(unix)]
        verify_link(&retained.symlink_metadata()?, exchange)?;
    } else {
        record_outcome(directory, outcome)?;
    }
    fs::remove_file(exchange)?;
    sync_directory(parent)
}
