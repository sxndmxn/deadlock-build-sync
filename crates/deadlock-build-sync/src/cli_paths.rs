use std::path::{Path, PathBuf};

use deadlock_data::{Result, home_directory, state_directory};
use deadlock_steam::{CacheLocation, CacheSearch, discover_cache, discover_restore_location};

use crate::cli_arguments::LocationArguments;

pub fn absolute_path(path: &Path) -> Result<PathBuf> {
    let expanded = if path == Path::new("~") {
        home_directory()?
    } else if let Ok(relative) = path.strip_prefix("~/") {
        home_directory()?.join(relative)
    } else {
        path.to_path_buf()
    };
    if expanded.try_exists()? {
        Ok(expanded.canonicalize()?)
    } else {
        Ok(std::path::absolute(expanded)?)
    }
}

pub fn artifact_directory(configured: Option<&Path>) -> Result<PathBuf> {
    match configured {
        Some(path) => absolute_path(path),
        None => absolute_path(&state_directory()?.join("artifacts")),
    }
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
