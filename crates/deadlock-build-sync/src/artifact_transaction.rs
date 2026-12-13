use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File, FileType};
use std::path::{Path, PathBuf};

use deadlock_data::{Error, Result, atomic_write_json, read_json, sha256, text};
use deadlock_guides::{HeroBuildCatalog, render_build_markdown};
use serde_json::json;

/// The catalog file that identifies an artifact directory.
pub const CATALOG_FILE: &str = "hero-builds.json";

pub const MANIFEST: &str = "artifact-sha256.json";

#[derive(Debug)]
pub struct ArtifactTransaction {
    destination: PathBuf,
    temporary: tempfile::TempDir,
    staged: PathBuf,
    lock: ArtifactLock,
}

#[derive(Debug)]
pub struct ArtifactLock(Option<File>);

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
    /// Keep the publication fixed from the final catalog check through the Steam write.
    pub(crate) fn lock_catalog(
        destination: &Path,
        selected: &HeroBuildCatalog,
    ) -> Result<ArtifactLock> {
        let (parent, name) = artifact_location(destination)?;
        let lock = lock_artifact_directory(parent, name)?;
        recover_pending_artifacts(destination)?;
        let catalog = read_catalog(destination)?;
        if &catalog != selected {
            return Err(Error::new(format!(
                "The catalog changed during installation. Check {}",
                destination.display()
            )));
        }
        Ok(lock)
    }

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
        let (parent, name) = artifact_location(destination)?;
        fs::create_dir_all(parent)?;
        let _lock = lock_artifact_directory(parent, name)?;
        recover_pending_artifacts(destination)?;
        require_artifact_directory(destination)
    }

    /// # Errors
    /// Returns an error when the directory replacement or recovery fails.
    pub fn commit(mut self) -> Result<()> {
        require_artifact_directory(&self.destination)?;
        require_artifact_directory(&self.staged)?;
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
                "schema_version": 2, "destination": name, "directory": directory,
                "catalog_sha256": deadlock_data::file_sha256(&self.staged.join(CATALOG_FILE))?,
                "previous_sha256": catalog_digest(&self.destination)?,
                "had_previous": had_previous,
            }),
        )?;
        let retained = self.temporary.keep();
        let install = || -> Result<()> {
            if had_previous {
                fs::rename(&self.destination, &previous)?;
                require_artifact_directory(&previous)?;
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
        Some(_) => {
            return Err(Error::new(format!(
                "The artifact destination must be a directory. Check {}",
                destination.display()
            )));
        }
    }
    if fs::read_dir(destination)?.next().is_none() {
        return Ok(());
    }
    let actual = artifact_files(destination)?;
    let catalog = destination.join(CATALOG_FILE);
    let mut problems = actual.clone();
    let mut hashes = BTreeMap::new();
    let mut reason = "has unexpected or modified files";
    if actual.contains(&catalog)
        && catalog.symlink_metadata()?.is_file()
        && let Ok(parsed) = HeroBuildCatalog::read(&catalog)
        && let Ok(documents) = build_documents(&parsed, false)
    {
        hashes.insert(CATALOG_FILE.to_owned(), sha256(&fs::read(&catalog)?));
        problems.remove(&catalog);
        let mut legacy = None;
        for (name, (_, text)) in documents {
            let relative = format!("builds/{name}.md");
            let path = destination.join(&relative);
            let bytes = if actual.contains(&path) && path.symlink_metadata()?.is_file() {
                fs::read(&path)?
            } else {
                Vec::new()
            };
            let matches = bytes == text.as_bytes() || {
                if legacy.is_none() {
                    legacy = Some(build_documents(&parsed, true)?);
                }
                legacy
                    .as_ref()
                    .and_then(|old| old.get(&name))
                    .is_some_and(|(_, guide)| bytes == guide.as_bytes())
            };
            if matches {
                problems.remove(&path);
            } else {
                problems.insert(path);
            }
            hashes.insert(relative, sha256(&bytes));
        }
        let manifest = destination.join(MANIFEST);
        if actual.contains(&manifest)
            && manifest.symlink_metadata()?.is_file()
            && let Ok(saved) = read_json(&manifest)
        {
            if saved == json!(hashes) {
                problems.remove(&manifest);
            } else {
                for (path, hash) in hashes {
                    if saved[&path] != hash {
                        problems.insert(destination.join(path));
                    }
                }
            }
        }
    } else if !actual.contains(&catalog) {
        reason = "has other files and no hero-builds.json";
    }
    if problems.is_empty() {
        return Ok(());
    }
    let paths = problems
        .iter()
        .map(|path| path.display().to_string())
        .collect::<Vec<_>>()
        .join("\n");
    Err(Error::new(format!(
        "The artifact directory {} {reason}. Preserve these paths.\n{paths}",
        destination.display()
    )))
}

pub fn build_documents(
    catalog: &HeroBuildCatalog,
    legacy: bool,
) -> Result<BTreeMap<String, (u64, String)>> {
    let mut documents = BTreeMap::<String, (u64, String)>::new();
    for build in &catalog.heroes {
        let (hero_id, text) = documents
            .entry(markdown_name(&build.hero_name))
            .or_insert_with(|| (build.hero_id, String::new()));
        if *hero_id != build.hero_id {
            return Err(Error::new(
                "Different heroes have the same Markdown file name",
            ));
        }
        if !text.is_empty() {
            text.push('\n');
        }
        let guide = if legacy {
            catalog.render_legacy_build_markdown(build)?
        } else {
            render_build_markdown(build, catalog)?
        };
        text.push_str(&guide);
    }
    Ok(documents)
}

fn markdown_name(hero_name: &str) -> String {
    hero_name
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() {
                character.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect()
}

fn artifact_files(directory: &Path) -> Result<BTreeSet<PathBuf>> {
    let mut files = BTreeSet::new();
    for entry in fs::read_dir(directory)? {
        let entry = entry?;
        if entry.file_name() == "builds" && entry.file_type()?.is_dir() {
            for doc in fs::read_dir(entry.path())? {
                files.insert(doc?.path());
            }
            if fs::read_dir(entry.path())?.next().is_none() {
                files.insert(entry.path());
            }
        } else {
            files.insert(entry.path());
        }
    }
    Ok(files)
}

pub fn check_destination(destination: &Path) -> Result<()> {
    // A trailing slash can make the operating system follow the final link.
    let (Some(parent), Some(name)) = (destination.parent(), destination.file_name()) else {
        return Err(Error::new(
            "Specify an artifact directory with a final directory name",
        ));
    };
    let destination = parent.join(name);
    if file_type(&destination)?.is_some_and(|kind| kind.is_symlink()) {
        return Err(Error::new(format!(
            "The artifact directory is a symbolic link. Preserve {} and its target {}",
            destination.display(),
            fs::read_link(&destination)?.display()
        )));
    }
    Ok(())
}

fn artifact_location(destination: &Path) -> Result<(&Path, &str)> {
    check_destination(destination)?;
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
    if !matches!(record["schema_version"].as_u64(), Some(1 | 2))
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
    verify_recovery_state(destination, &retained, &record, had_previous)?;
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
    if file_type(&retained)?.is_some() {
        require_artifact_directory(destination)?;
        for entry in fs::read_dir(&retained)? {
            let path = entry?.path();
            if path != previous && path != retained.join("new") {
                return Err(Error::new(format!(
                    "Unexpected recovery path {}",
                    path.display()
                )));
            }
            require_artifact_directory(&path)?;
        }
    }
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
        return Err(Error::new(format!(
            "The recovery path must be a directory. Check {}",
            path.display()
        )));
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

/// Empty previous directories have no catalog.
fn catalog_digest(directory: &Path) -> Result<Option<String>> {
    let path = directory.join(CATALOG_FILE);
    match file_type(&path)? {
        Some(kind) if kind.is_file() => deadlock_data::file_sha256(&path).map(Some),
        Some(_) => Err(Error::new(format!(
            "Expected a regular file at {}",
            path.display()
        ))),
        None => Ok(None),
    }
}

pub fn read_catalog(directory: &Path) -> Result<HeroBuildCatalog> {
    check_destination(directory)?;
    let path = directory.join(CATALOG_FILE);
    let digest = catalog_digest(directory)?
        .ok_or_else(|| Error::new(format!("Missing catalog at {}", path.display())))?;
    let manifest = directory.join(MANIFEST);
    if let Some(kind) = file_type(&manifest)?
        && (!kind.is_file() || read_json(&manifest)?[CATALOG_FILE] != digest)
    {
        return Err(Error::new(format!(
            "The catalog differs from the artifact record. Check {} and {}",
            path.display(),
            manifest.display()
        )));
    }
    HeroBuildCatalog::read(&path)
}

/// Identify the two sides of each rename before recovery changes any path.
fn verify_recovery_state(
    destination: &Path,
    retained: &Path,
    record: &serde_json::Value,
    had_previous: bool,
) -> Result<()> {
    let previous = retained.join("previous");
    let staged = retained.join("new");
    require_directory_or_missing(&staged)?;
    let exists = |path: &Path| file_type(path).map(|kind| kind.is_some());
    let inconsistent = || {
        Error::new(format!(
            "Cannot verify artifact recovery. Preserve these paths.\n{}\n{}\n{}",
            destination.display(),
            previous.display(),
            staged.display()
        ))
    };
    let (new_path, old_path): (&Path, &Path) =
        match (exists(destination)?, exists(&previous)?, exists(&staged)?) {
            // The previous directory is still in place, or recovery restored it.
            (true, false, true) if had_previous => (&staged, destination),
            // The process moved the previous directory but did not publish the new one.
            (false, saved, true) if saved == had_previous => (&staged, &previous),
            (true, saved, false) if saved == had_previous => (destination, previous.as_path()),
            _ => return Err(inconsistent()),
        };
    let digest = catalog_digest(new_path)?.ok_or_else(inconsistent)?;
    if record["schema_version"] == 2
        && (record["catalog_sha256"] != digest
            || record["previous_sha256"] != json!(catalog_digest(old_path)?))
    {
        return Err(inconsistent());
    }
    require_artifact_directory(new_path)?;
    require_artifact_directory(old_path)?;
    Ok(())
}
