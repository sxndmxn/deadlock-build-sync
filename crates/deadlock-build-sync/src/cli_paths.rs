use std::path::{Path, PathBuf};

use deadlock_data::{Error, Result, home_directory, state_directory};
use deadlock_steam::{CacheLocation, CacheSearch, discover_cache, discover_restore_location};

use crate::cli_arguments::LocationArguments;

fn expand_path(path: &Path) -> Result<PathBuf> {
    let expanded = if path == Path::new("~") {
        home_directory()?
    } else if let Ok(relative) = path.strip_prefix("~/") {
        home_directory()?.join(relative)
    } else {
        path.to_path_buf()
    };
    Ok(std::path::absolute(expanded)?)
}

pub fn absolute_path(path: &Path) -> Result<PathBuf> {
    let expanded = expand_path(path)?;
    if expanded.try_exists()? {
        Ok(expanded.canonicalize()?)
    } else {
        Ok(expanded)
    }
}

pub fn artifact_directory(configured: Option<&Path>) -> Result<PathBuf> {
    let directory = match configured {
        Some(path) => expand_path(path)?,
        None => state_directory()?.join("artifacts"),
    };
    if directory.to_str().is_none() {
        return Err(Error::new("The artifact directory requires a UTF-8 path"));
    }
    // Preserve the final component so the transaction can reject links, including broken links.
    crate::artifact_transaction::check_destination(&directory)?;
    Ok(directory)
}

pub fn cache_location(arguments: &LocationArguments) -> Result<CacheLocation> {
    discover_cache(&cache_search(arguments)?, &home_directory()?)
}

pub fn restore_location(arguments: &LocationArguments) -> Result<CacheLocation> {
    discover_restore_location(&cache_search(arguments)?, &home_directory()?)
}

fn cache_search(arguments: &LocationArguments) -> Result<CacheSearch> {
    Ok(CacheSearch {
        account_id: arguments.account_id,
        cache_path: arguments
            .cache_path
            .as_deref()
            .map(absolute_path)
            .transpose()?,
    })
}
