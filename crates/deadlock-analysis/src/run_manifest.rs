//! The manifest of an analysis run: the cohort, the captured sources, and the extraction counts.

use std::collections::BTreeMap;

use deadlock_data::{Error, Result, atomic_write_json, read_json};
use serde::{Deserialize, Serialize};

use crate::refresh_configuration::{CohortRecord, RunPaths};

pub const MANIFEST_SCHEMA_VERSION: u32 = 3;

/// The fingerprint of the extraction SQL that this executable runs.
///
/// A resumed run must have the same fingerprint, because the SQL defines the extracted tables.
pub const EXTRACTION_SQL_SHA256: &str = env!("DEADLOCK_EXTRACTION_SQL_SHA256");

/// `manifest.json` in the run directory.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RunManifest {
    pub schema_version: u32,
    pub run_id: String,
    pub api_origin: String,
    pub database_sha256: Option<String>,
    pub api_sha256: BTreeMap<String, String>,
    pub method: String,
    pub rules: Option<deadlock_guides::BuildRules>,
    pub completed: bool,
    pub ability_start: i64,
    pub development_end: Option<i64>,

    pub cohort: CohortRecord,
    pub sources: SourceRecord,
    /// The extraction counts. A run without them did not complete its extraction.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extraction: Option<ExtractionRecord>,
    /// The fingerprint of the extraction SQL. Runs before this field have none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extraction_sql_sha256: Option<String>,
}

/// The API sources that a run captured in its `raw` directory.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceRecord {
    pub client_version: u64,
    pub active_heroes: u64,
    pub shop_items: u64,
    /// The fingerprint of each source file, by file name.
    pub source_sha256: BTreeMap<String, String>,
}

/// The row counts of the extracted tables.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExtractionRecord {
    pub player_matches: u64,
    pub match_folds: u64,
    pub purchases: u64,
    pub heroes: u64,
    pub source_snapshot_version: u64,
}

impl RunManifest {
    /// # Errors
    /// Returns an error when the manifest is missing or malformed.
    pub fn read(paths: &RunPaths) -> Result<Self> {
        let mut document = read_json(&paths.manifest())?;
        let invalid = || Error::new("Cannot verify this analysis run. Use a new --run-id");
        let binding = document
            .as_object_mut()
            .and_then(|object| object.remove("input_sha256"))
            .ok_or_else(invalid)?;
        if binding != deadlock_data::fingerprint(&document)? {
            return Err(invalid());
        }
        let manifest: Self = serde_json::from_value(document).map_err(|_| invalid())?;
        if manifest.schema_version != MANIFEST_SCHEMA_VERSION
            || paths.run.file_name().and_then(|name| name.to_str()) != Some(&manifest.run_id)
            || manifest.extraction_sql_sha256.as_deref() != Some(EXTRACTION_SQL_SHA256)
            || manifest.method != deadlock_guides::HERO_BUILD_METHOD
            || manifest.extraction.is_none()
            || paths.database().with_extension("duckdb.wal").try_exists()?
            || manifest.database_sha256.as_ref()
                != Some(&deadlock_data::file_sha256(&paths.database())?)
        {
            return Err(invalid());
        }
        crate::sources::validate_source_fingerprints(paths, &manifest.sources)?;
        manifest.verify_api(paths)?;
        Ok(manifest)
    }

    fn verify_api(&self, paths: &RunPaths) -> Result<()> {
        for name in [
            crate::api_inputs::API_INPUTS_FILE,
            crate::api_inputs::DEVELOPMENT_INPUTS_FILE,
        ] {
            let path = paths.raw.join(name);
            match self.api_sha256.get(name) {
                None if !self.completed && !path.try_exists()? => (),
                Some(hash) if path.is_file() && *hash == deadlock_data::file_sha256(&path)? => (),
                _ => {
                    return Err(Error::new(format!(
                        "Cannot verify {name}. Use a new --run-id"
                    )));
                }
            }
        }
        if (!self.api_sha256.is_empty() && self.rules.is_none())
            || (self
                .api_sha256
                .contains_key(crate::api_inputs::DEVELOPMENT_INPUTS_FILE)
                && self.development_end.is_none())
            || self.ability_start < deadlock_data::parse_timestamp(&self.cohort.since)?
            || self.ability_start > deadlock_data::parse_timestamp(&self.cohort.as_of)?
        {
            return Err(Error::new(
                "Incomplete request identity. Use a new --run-id",
            ));
        }
        Ok(())
    }

    pub(crate) fn bind_requests(
        &mut self,
        origin: &str,
        rules: deadlock_guides::BuildRules,
        since: i64,
    ) -> Result<()> {
        if self.api_origin != origin
            || self.rules.is_some_and(|saved| saved != rules)
            || self.ability_start != since
        {
            return Err(Error::new("Request settings changed. Use a new --run-id"));
        }
        self.rules = Some(rules);
        Ok(())
    }

    pub(crate) fn checkpoint(&mut self, paths: &RunPaths, name: &str) -> Result<()> {
        self.api_sha256.insert(
            name.into(),
            deadlock_data::file_sha256(&paths.raw.join(name))?,
        );
        self.write(paths)
    }

    /// # Errors
    /// Returns an error when the write fails.
    pub fn write(&self, paths: &RunPaths) -> Result<()> {
        let mut document = serde_json::to_value(self)?;
        document["input_sha256"] = deadlock_data::fingerprint(&document)?.into();
        atomic_write_json(&paths.manifest(), &document)
    }

    /// # Errors
    /// Returns an error when the run has no extraction counts.
    pub fn extraction(&self) -> Result<&ExtractionRecord> {
        self.extraction
            .as_ref()
            .ok_or_else(|| Error::new("Run manifest has no completed extraction"))
    }
}
