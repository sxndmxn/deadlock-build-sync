use std::fs::{self, File, FileType};
use std::path::{Path, PathBuf};

use deadlock_data::{Error, Result, atomic_write_json, read_json, text};
use serde_json::json;

/// The catalog file that identifies an artifact directory.
pub const CATALOG_FILE: &str = "hero-builds.json";

#[derive(Debug)]
pub struct ArtifactTransaction {
    destination: PathBuf,
    temporary: tempfile::TempDir,
    staged: PathBuf,
    lock: ArtifactLock,
}

#[derive(Debug)]
struct ArtifactLock(Option<File>);

impl ArtifactLock {
    fn unlock(&mut self) -> std::io::Result<()> {
        self.0.take().map_or(Ok(()), |file| file.unlock())
    }
}

impl Drop for ArtifactLock {
    fn drop(&mut self) {
        // A child process can briefly hold this file open after a fork.
        let _ = self.unlock();
    }
}

impl ArtifactTransaction {
    /// # Errors
    /// Returns an error when the destination is unsafe or the staging directory is unavailable.
    pub fn new(destination: &Path) -> Result<Self> {
        let (parent, name) = artifact_location(destination)?;
        fs::create_dir_all(parent)?;
        let lock = lock_artifact_directory(parent, name)?;
        recover_pending_artifacts(destination)?;
        require_artifact_directory(destination)?;
        let temporary = tempfile::Builder::new()
            .prefix(".deadlock-artifacts.")
            .tempdir_in(parent)?;
        let staged = temporary.path().join("new");
        fs::create_dir(&staged)?;
        Ok(Self {
            destination: destination.into(),
            temporary,
            staged,
            lock,
        })
    }

    #[must_use]
    pub fn staged(&self) -> &Path {
        &self.staged
    }

    /// Completes an interrupted installation.
    ///
    /// # Errors
    /// Returns an error when recovery files are invalid or the artifact lock is unavailable.
    pub fn recover(destination: &Path) -> Result<()> {
        let (parent, name) = artifact_location(destination)?;
        if file_type(&journal_path(parent, name))?.is_none()
            && file_type(&lock_path(parent, name))?.is_none()
        {
            return Ok(());
        }
        let _lock = lock_artifact_directory(parent, name)?;
        recover_pending_artifacts(destination)
    }

    /// Completes an interrupted installation and checks that a new installation can replace
    /// the destination. Call it before a long generation, so a refusal comes first.
    ///
    /// # Errors
    /// Returns an error when recovery fails or the destination holds other files.
    pub fn prepare(destination: &Path) -> Result<()> {
        Self::recover(destination)?;
        require_artifact_directory(destination)
    }

    /// # Errors
    /// Returns an error when the directory replacement or recovery fails.
    pub fn commit(mut self) -> Result<()> {
        let previous = self.temporary.path().join("previous");
        let had_previous = file_type(&self.destination)?.is_some();
        let (parent, name) = artifact_location(&self.destination)?;
        File::open(self.temporary.path())?.sync_all()?;
        let directory = self
            .temporary
            .path()
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or_else(|| Error::new("Artifact recovery directory has no valid name"))?;
        atomic_write_json(
            &journal_path(parent, name),
            &json!({
                "schema_version": 1, "destination": name, "directory": directory,
                "had_previous": had_previous,
            }),
        )?;
        let retained = self.temporary.keep();
        let install = || -> Result<()> {
            if had_previous {
                fs::rename(&self.destination, &previous)?;
                File::open(&retained)?.sync_all()?;
                File::open(parent)?.sync_all()?;
            }
            fs::rename(&self.staged, &self.destination)?;
            File::open(&retained)?.sync_all()?;
            File::open(parent)?.sync_all()?;
            Ok(())
        };
        if let Err(error) = install() {
            return match recover_pending_artifacts(&self.destination) {
                Ok(()) => Err(error.context("Artifact installation failed. Recovery completed")),
                Err(recovery) => Err(Error::new(format!(
                    "Artifact installation failed: {error}. Recovery failed: {recovery}. Recovery files: {}",
                    retained.display()
                ))),
            };
        }
        recover_pending_artifacts(&self.destination)?;
        self.lock.unlock()?;
        Ok(())
    }
}

/// Installation replaces the complete destination, so it must be absent, empty, or an
/// artifact directory with a catalog. Other directories are user data.
fn require_artifact_directory(destination: &Path) -> Result<()> {
    match file_type(destination)? {
        None => return Ok(()),
        Some(kind) if kind.is_dir() => (),
        Some(_) => return Err(Error::new("The artifact destination must be a directory")),
    }
    if destination.join(CATALOG_FILE).is_file() || fs::read_dir(destination)?.next().is_none() {
        return Ok(());
    }
    Err(Error::new(format!(
        "The artifact directory {} has other files and no {CATALOG_FILE}. Use an empty directory or an earlier artifact directory",
        destination.display()
    )))
}

fn artifact_location(destination: &Path) -> Result<(&Path, &str)> {
    let parent = destination
        .parent()
        .ok_or_else(|| Error::new("Artifact directory has no parent"))?;
    let name = destination
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| Error::new("Artifact directory has no valid name"))?;
    Ok((parent, name))
}

fn lock_artifact_directory(parent: &Path, name: &str) -> Result<ArtifactLock> {
    let lock = File::options()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(lock_path(parent, name))?;
    lock.try_lock()
        .map_err(|error| Error::new(format!("Cannot lock the artifact directory: {error}")))?;
    Ok(ArtifactLock(Some(lock)))
}

fn lock_path(parent: &Path, name: &str) -> PathBuf {
    parent.join(format!(".{name}.lock"))
}

fn journal_path(parent: &Path, name: &str) -> PathBuf {
    parent.join(format!(".{name}.transaction.json"))
}

fn recover_pending_artifacts(destination: &Path) -> Result<()> {
    let (parent, name) = artifact_location(destination)?;
    let journal = journal_path(parent, name);
    match file_type(&journal)? {
        None => return Ok(()),
        Some(kind) if kind.is_file() => (),
        Some(_) => {
            return Err(Error::new(
                "Artifact recovery journal must be a regular file",
            ));
        }
    }
    let record = read_json(&journal)?;
    let directory = text(&record, "directory")?;
    let had_previous = record["had_previous"]
        .as_bool()
        .ok_or_else(|| Error::new("Artifact recovery journal has no previous-directory state"))?;
    if record["schema_version"] != 1
        || record["destination"] != name
        || directory == name
        || !directory.starts_with(".deadlock-artifacts.")
        || Path::new(directory)
            .file_name()
            .and_then(|name| name.to_str())
            != Some(directory)
    {
        return Err(Error::new(
            "Artifact recovery journal has an invalid identity",
        ));
    }
    let retained = parent.join(directory);
    require_directory_or_missing(&retained)?;
    require_directory_or_missing(destination)?;
    let previous = retained.join("previous");
    require_directory_or_missing(&previous)?;
    if !had_previous && file_type(&previous)?.is_some() {
        return Err(Error::new(
            "Artifact recovery journal contradicts the previous directory",
        ));
    }
    if file_type(destination)?.is_none() && had_previous {
        if file_type(&previous)?.is_none() {
            return Err(Error::new(
                "Previous artifact directory is missing during recovery",
            ));
        }
        fs::rename(&previous, destination)?;
        File::open(&retained)?.sync_all()?;
    }
    File::open(parent)?.sync_all()?;
    fs::remove_file(&journal)?;
    File::open(parent)?.sync_all()?;
    if file_type(&retained)?.is_some() {
        fs::remove_dir_all(&retained)?;
        File::open(parent)?.sync_all()?;
    }
    Ok(())
}

fn require_directory_or_missing(path: &Path) -> Result<()> {
    if file_type(path)?.is_some_and(|kind| !kind.is_dir()) {
        return Err(Error::new("Artifact recovery path must be a directory"));
    }
    Ok(())
}

fn file_type(path: &Path) -> Result<Option<FileType>> {
    match fs::symlink_metadata(path) {
        Ok(metadata) => Ok(Some(metadata.file_type())),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.into()),
    }
}
