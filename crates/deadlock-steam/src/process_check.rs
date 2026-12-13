use std::fs;
use std::io::{ErrorKind, Read};
use std::path::Path;

use deadlock_data::{Error, Result};

pub trait ProcessInspection {
    /// # Errors
    /// Returns an error when Deadlock is running or its process state is unknown.
    fn require_stopped(&self) -> Result<()>;
}

#[derive(Clone, Copy, Debug, Default)]
pub struct LinuxProcesses;

impl ProcessInspection for LinuxProcesses {
    fn require_stopped(&self) -> Result<()> {
        require_deadlock_stopped()
    }
}

/// # Errors
/// Returns an error when process inspection fails or Deadlock is running.
pub fn require_deadlock_stopped() -> Result<()> {
    check_process_directory(Path::new("/proc"))
}

fn check_process_directory(root: &Path) -> Result<()> {
    let entries = fs::read_dir(root)
        .map_err(|error| Error::new(format!("Cannot check running processes: {error}")))?;
    for entry in entries {
        let entry = entry?;
        if entry
            .file_name()
            .to_str()
            .is_some_and(|name| !name.is_empty() && name.bytes().all(|byte| byte.is_ascii_digit()))
        {
            check_command(&entry.path())?;
        }
    }
    Ok(())
}

fn check_command(directory: &Path) -> Result<()> {
    for field in ["comm", "cmdline"] {
        let read = || -> std::io::Result<Vec<u8>> {
            let mut bytes = Vec::new();
            fs::File::open(directory.join(field))?
                .take(1024 * 1024)
                .read_to_end(&mut bytes)?;
            Ok(bytes)
        };
        let bytes = match read() {
            Ok(bytes) => bytes,
            Err(error) if can_ignore_process_error(directory, error.kind())? => return Ok(()),
            Err(error) => {
                return Err(Error::new(format!(
                    "Cannot read {}. {error}",
                    directory.join(field).display()
                )));
            }
        };
        let first = bytes.split(|byte| *byte == 0).next().unwrap_or_default();
        if is_deadlock_executable(&String::from_utf8_lossy(first)) {
            return Err(Error::new(
                "Deadlock is running. Close Deadlock before you change the Steam cache",
            ));
        }
    }
    Ok(())
}

fn can_ignore_process_error(directory: &Path, kind: ErrorKind) -> Result<bool> {
    if kind == ErrorKind::NotFound {
        return Ok(!directory.try_exists()?);
    }
    #[cfg(unix)]
    if kind == ErrorKind::PermissionDenied {
        use std::os::unix::fs::MetadataExt;
        let uid = fs::metadata(directory.with_file_name("self"))?.uid();
        // A process can have different real, effective, saved, and file system user IDs.
        let status = fs::read(directory.join("status"))?;
        let status = String::from_utf8_lossy(&status);
        if let Some(values) = status.lines().find_map(|line| line.strip_prefix("Uid:")) {
            let mut ids = values.split_whitespace();
            return Ok(ids.clone().count() == 4
                && ids.all(|value| value.parse::<u32>().is_ok_and(|id| id != uid)));
        }
    }
    Ok(false)
}

fn is_deadlock_executable(command: &str) -> bool {
    let command = command.trim_end();
    let is_game = |path: &str| {
        let name = path.rsplit(['/', '\\']).next().unwrap_or_default();
        name.eq_ignore_ascii_case("deadlock") || name.eq_ignore_ascii_case("deadlock.exe")
    };
    if let Some(quoted) = command.strip_prefix('"') {
        return quoted
            .split_once('"')
            .is_some_and(|(path, _)| is_game(path));
    }
    // Wine can store the executable and its flags in one argument.
    let path = command.split_once(" -").map_or(command, |(path, _)| path);
    is_game(path) || command.split_whitespace().next().is_some_and(is_game)
}

#[cfg(test)]
mod tests {
    use super::{Result, check_process_directory};
    use std::fs;

    #[test]
    fn distinguish_missing_process_from_unreadable_fields() -> Result<()> {
        let root = tempfile::tempdir()?;
        let path = root.path().join("43");
        assert!(super::check_command(&path).is_ok());
        fs::create_dir(&path)?;
        assert!(super::check_command(&path).is_err());
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn require_user_identity_after_permission_denial() -> Result<()> {
        use std::io::ErrorKind::PermissionDenied;
        use std::os::unix::fs::MetadataExt;

        let root = tempfile::tempdir()?;
        let process = root.path().join("44");
        fs::create_dir(&process)?;
        fs::create_dir(root.path().join("self"))?;
        let uid = fs::metadata(root.path().join("self"))?.uid();
        let other = uid ^ 1;
        let status = process.join("status");
        let ignored = || super::can_ignore_process_error(&process, PermissionDenied);
        fs::write(&status, "Uid: invalid")?;
        assert!(!ignored()?);
        fs::write(&status, format!("Uid: {other} {uid} {other} {other}"))?;
        assert!(!ignored()?);
        fs::write(&status, format!("Uid: {other} {other} {other} {other}"))?;
        assert!(ignored()?);
        Ok(())
    }

    #[test]
    fn detect_proton_executable_with_flags() -> Result<()> {
        let root = tempfile::tempdir()?;
        let process = root.path().join("41");
        fs::create_dir(&process)?;
        fs::write(process.join("comm"), b"MainThrd\n")?;
        fs::write(
            process.join("cmdline"),
            b"S:\\Steam Library\\deadlock.exe -steam -novid\0",
        )?;
        assert!(check_process_directory(root.path()).is_err());
        Ok(())
    }

    #[test]
    fn ignore_game_path_in_other_arguments() -> Result<()> {
        let root = tempfile::tempdir()?;
        let process = root.path().join("42");
        fs::create_dir(&process)?;
        fs::write(process.join("comm"), b"editor\n")?;
        fs::write(
            process.join("cmdline"),
            b"/bin/editor\0/home/player/deadlock\0",
        )?;
        assert!(check_process_directory(root.path()).is_ok());
        Ok(())
    }
}
