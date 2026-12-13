use std::fs::{File, OpenOptions, TryLockError};
use std::io::ErrorKind;
use std::path::Path;
use std::time::Duration;

use deadlock_data::{Error, Result, parse_timestamp, trace_operation};

use crate::extraction::extract_cohort;
use crate::refresh_configuration::{
    Cohort, RANK_RESET_AT, RefreshRequest, RunPaths, is_automatic_run_id,
};
use crate::run_manifest::{EXTRACTION_SQL_SHA256, MANIFEST_SCHEMA_VERSION, RunManifest};
use crate::sources::{capture_sources, read_snapshot_patch};

const RUN_LOCK_FILE: &str = ".refresh.lock";
const UNLOCKED_RUN_MINIMUM_AGE: Duration = Duration::from_secs(3600);

/// An extracted run and the lock that keeps other processes from changing it.
#[derive(Debug)]
pub struct ExtractedRun {
    pub paths: RunPaths,
    _lock: RunLock,
}

#[derive(Debug)]
struct RunLock(File);

impl Drop for RunLock {
    fn drop(&mut self) {
        // A child process can still hold the file open when the run ends.
        let _ = self.0.unlock();
    }
}

impl ExtractedRun {
    /// Removes the other runs whose identifier has the automatic format, and returns their count.
    ///
    /// Runs with another identifier stay. A run that another process locks stays.
    /// A run that changed in the last hour stays.
    /// A failed removal prints a warning, because the build itself is complete.
    #[must_use]
    pub fn remove_other_automatic_runs(&self) -> usize {
        let Some(results) = self.paths.run.parent() else {
            return 0;
        };
        let entries = match std::fs::read_dir(results) {
            Ok(entries) => entries,
            Err(error) => {
                eprintln!("Warning: Cannot read analysis runs: {error}");
                return 0;
            }
        };
        let mut removed = 0;
        for entry in entries {
            let path = match entry {
                Ok(entry) => entry.path(),
                Err(error) => {
                    eprintln!("Warning: Cannot read analysis runs: {error}");
                    continue;
                }
            };
            if path.file_name() == self.paths.run.file_name()
                || !path
                    .file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(is_automatic_run_id)
            {
                continue;
            }
            match remove_unlocked_run(&path) {
                Ok(true) => removed += 1,
                Ok(false) => (),
                Err(error) if error.kind() == ErrorKind::NotFound => (),
                Err(error) => eprintln!(
                    "Warning: Cannot remove analysis run {}: {error}",
                    path.display()
                ),
            }
        }
        removed
    }
}

/// Removes a run directory unless another process can own it, and returns whether it removed it.
///
/// A new run creates its directory, then its lock file, and then it locks the file.
/// Thus a run that changed in the last hour stays, also when nothing locks it.
fn remove_unlocked_run(path: &Path) -> std::io::Result<bool> {
    let metadata = std::fs::symlink_metadata(path)?;
    if !metadata.is_dir()
        || metadata.modified()?.elapsed().unwrap_or_default() < UNLOCKED_RUN_MINIMUM_AGE
    {
        return Ok(false);
    }
    let lock_path = path.join(RUN_LOCK_FILE);
    let lock = match std::fs::symlink_metadata(&lock_path) {
        Ok(lock) if lock.is_file() => {
            let lock = File::open(lock_path)?;
            match lock.try_lock() {
                Ok(()) => Some(lock),
                Err(TryLockError::WouldBlock) => return Ok(false),
                Err(TryLockError::Error(error)) => return Err(error),
            }
        }
        Ok(_) => return Err(std::io::Error::other("The run lock is not a regular file")),
        Err(error) if error.kind() == ErrorKind::NotFound => None,
        Err(error) => return Err(error),
    };
    std::fs::remove_dir_all(path)?;
    drop(lock);
    Ok(true)
}

/// Captures sources and extracts the cohort, or reuses a completed extraction with `resume`.
///
/// # Errors
/// Returns an error when source capture, snapshot identity, or extraction fails.
pub fn extract_run(request: &RefreshRequest) -> Result<ExtractedRun> {
    if request.resume && request.run_id.is_none() {
        return Err(Error::new("Resume requires --run-id."));
    }
    request.extraction_resources.validate()?;
    request.ranks.validate()?;
    let paths = RunPaths::create(&request.root, request.run_id.as_deref())?;
    let lock = OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(paths.run.join(RUN_LOCK_FILE))?;
    lock.try_lock()
        .map_err(|error| Error::new(format!("Analysis run is locked: {error}")))?;
    let lock = RunLock(lock);
    if request.resume {
        validate_resume(&paths, request)?;
    } else {
        capture_run(&paths, request)?;
    }
    Ok(ExtractedRun { paths, _lock: lock })
}

fn cohort_start(requested: i64) -> Result<i64> {
    Ok(requested.max(parse_timestamp(RANK_RESET_AT)?))
}

fn validate_resume(paths: &RunPaths, request: &RefreshRequest) -> Result<()> {
    let manifest = RunManifest::read(paths)?;
    if manifest.api_origin != request.api_base_url {
        return Err(Error::new("API origin changed. Use a new --run-id"));
    }
    if manifest.cohort.ranks()? != request.ranks {
        return Err(Error::new("Resume requires matching source ranks"));
    }
    validate_resume_times(
        &manifest.cohort.since,
        &manifest.cohort.as_of,
        request.since,
        request.as_of,
    )
}

fn validate_resume_times(
    recorded_start: &str,
    recorded_end: &str,
    requested_start: Option<i64>,
    requested_end: Option<i64>,
) -> Result<()> {
    for (recorded, requested) in [
        (
            recorded_start,
            requested_start.map(cohort_start).transpose()?,
        ),
        (recorded_end, requested_end),
    ] {
        if let Some(requested) = requested
            && requested != parse_timestamp(recorded)?
        {
            return Err(Error::new(
                "Resume timestamps must match the source snapshot",
            ));
        }
    }
    Ok(())
}

fn capture_run(paths: &RunPaths, request: &RefreshRequest) -> Result<()> {
    if paths.manifest().exists() {
        return Err(Error::new(
            "Use a new --run-id to preserve the previous source snapshot",
        ));
    }
    let as_of = request
        .as_of
        .unwrap_or_else(|| chrono::Utc::now().timestamp());
    let sources = trace_operation("analysis.capture_sources", Some("capture_sources"), || {
        capture_sources(paths, &request.api_base_url)
    })?;
    let patch = read_snapshot_patch(paths, as_of)?;
    // An explicit --since can start before the latest feed post, because the
    // feed also lists posts without balance changes, such as hero releases.
    let since = cohort_start(request.since.unwrap_or(patch.start_timestamp))?;
    let cohort = Cohort {
        ranks: request.ranks,
        since,
        as_of,
    };
    let mut manifest = RunManifest {
        schema_version: MANIFEST_SCHEMA_VERSION,
        run_id: paths
            .run
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or_else(|| Error::new("Invalid run name"))?
            .into(),
        api_origin: request.api_base_url.clone(),
        database_sha256: None,
        api_sha256: std::collections::BTreeMap::new(),
        method: deadlock_guides::HERO_BUILD_METHOD.into(),
        rules: None,
        completed: false,
        ability_start: since.max(patch.start_timestamp),
        development_end: None,
        cohort: cohort.record()?,
        sources,
        extraction: None,
        extraction_sql_sha256: Some(EXTRACTION_SQL_SHA256.into()),
    };
    manifest.write(paths)?;
    manifest.extraction = Some(extract_cohort(
        paths,
        &cohort,
        request.extraction_resources,
    )?);
    manifest.database_sha256 = Some(deadlock_data::file_sha256(&paths.database())?);
    manifest.write(paths)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apply_rank_reset_to_capture_and_resume() -> Result<()> {
        let reset = parse_timestamp(RANK_RESET_AT)?;
        for (requested, expected) in [(reset - 1, reset), (reset, reset), (reset + 1, reset + 1)] {
            let start = cohort_start(requested)?;
            assert_eq!(start, expected);
            validate_resume_times(
                &deadlock_data::format_timestamp(start)?,
                "2026-08-01",
                Some(requested),
                None,
            )?;
            assert_eq!(
                validate_resume_times(RANK_RESET_AT, "2026-08-01", Some(requested), None).is_ok(),
                requested <= reset,
            );
        }
        Ok(())
    }
}
