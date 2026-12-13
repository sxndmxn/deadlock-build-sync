use std::collections::BTreeMap;
use std::path::Path;
use std::time::Duration;

use deadlock_data::{Error, Result, trace_operation};
use duckdb::{Connection, Row, ToSql, types::Value as SqlValue};
use serde::de::DeserializeOwned;

use crate::refresh_configuration::ExtractionResources;

pub type Parameters = BTreeMap<String, SqlValue>;

#[derive(Debug)]
pub struct AnalysisDatabase {
    connection: Connection,
}

impl AnalysisDatabase {
    /// # Errors
    /// Returns an error when the connection or the resource settings are invalid.
    pub fn open(path: &Path, resources: ExtractionResources) -> Result<Self> {
        resources.validate()?;
        let configuration = duckdb::Config::default()
            .threads(i64::from(resources.threads))
            .map_err(|error| convert_database_error(&error))?
            .max_memory(&format!("{}MB", resources.memory_limit_mb))
            .map_err(|error| convert_database_error(&error))?;
        Ok(Self {
            connection: Connection::open_with_flags(path, configuration)
                .map_err(|error| convert_database_error(&error))?,
        })
    }

    pub(crate) fn open_read_only(
        path: &Path,
        temporary: &Path,
        resources: ExtractionResources,
    ) -> Result<Self> {
        resources.validate()?;
        std::fs::create_dir_all(temporary)?;
        let configuration = duckdb::Config::default()
            .access_mode(duckdb::AccessMode::ReadOnly)
            .map_err(|error| convert_database_error(&error))?
            .threads(i64::from(resources.threads))
            .map_err(|error| convert_database_error(&error))?
            .max_memory(&format!("{}MB", resources.memory_limit_mb))
            .map_err(|error| convert_database_error(&error))?
            .with("temp_directory", temporary.to_string_lossy())
            .map_err(|error| convert_database_error(&error))?;
        Ok(Self {
            connection: Connection::open_with_flags(path, configuration)
                .map_err(|error| convert_database_error(&error))?,
        })
    }

    /// Opens one more connection to the same database, for use on another thread.
    pub(crate) fn try_clone(&self) -> Result<Self> {
        Ok(Self {
            connection: self
                .connection
                .try_clone()
                .map_err(|error| convert_database_error(&error))?,
        })
    }

    /// # Errors
    /// Returns an error when the database rejects the statement.
    pub fn execute(&self, sql: &str, parameters: &Parameters) -> Result<()> {
        trace_operation("analysis.database.execute", None, || {
            if parameters.is_empty() {
                self.connection
                    .execute_batch(sql)
                    .map_err(|error| convert_database_error(&error))?;
            } else {
                self.connection
                    .execute(sql, collect_parameter_references(parameters).as_slice())
                    .map_err(|error| convert_database_error(&error))?;
            }
            Ok(())
        })
    }

    pub(crate) fn retry_transaction(
        &self,
        mut operation: impl FnMut() -> Result<()>,
    ) -> Result<()> {
        for attempt in 0..4 {
            self.execute("BEGIN TRANSACTION", &Parameters::new())?;
            let result = operation().and_then(|()| self.execute("COMMIT", &Parameters::new()));
            if let Err(error) = result {
                // DuckDB also rolls back a transaction when its commit fails.
                let _ = self.execute("ROLLBACK", &Parameters::new());
                if attempt == 3 || !is_retryable_error(&error) {
                    return Err(error);
                }
                std::thread::sleep(Duration::from_millis(100 << attempt));
            } else {
                return Ok(());
            }
        }
        Err(Error::new("Cache transaction exhausted its retries"))
    }

    pub(crate) fn execute_remote(&self, sql: &str, parameters: &Parameters) -> Result<()> {
        for attempt in 0..4 {
            match self.execute(sql, parameters) {
                Ok(()) => return Ok(()),
                Err(error) if attempt < 3 && is_retryable_error(&error) => {
                    let delay = 1 << attempt;
                    eprintln!("Remote snapshot data is unavailable. Retry after {delay} seconds");
                    std::thread::sleep(Duration::from_secs(delay));
                }
                Err(error) => return Err(error),
            }
        }
        Err(Error::new("Remote query has no remaining attempts"))
    }

    pub(crate) fn count(&self, sql: &str, parameters: &Parameters) -> Result<u64> {
        self.connection
            .query_row(
                sql,
                collect_parameter_references(parameters).as_slice(),
                |row| row.get(0),
            )
            .map_err(|error| convert_database_error(&error))
    }

    pub(crate) fn query_rows<T: DeserializeOwned>(
        &self,
        sql: &str,
        parameters: &Parameters,
    ) -> Result<Vec<T>> {
        let mut rows = Vec::new();
        self.visit_rows(sql, parameters, |row| {
            rows.push(row);
            Ok(())
        })?;
        Ok(rows)
    }

    pub(crate) fn visit_rows<T: DeserializeOwned>(
        &self,
        sql: &str,
        parameters: &Parameters,
        mut visit: impl FnMut(T) -> Result<()>,
    ) -> Result<()> {
        let query = format!(
            "SELECT to_json(result) FROM ({}) AS result",
            sql.trim().trim_end_matches(';')
        );
        self.visit_query(&query, parameters, |row| {
            let json: String = row.get(0).map_err(|error| convert_database_error(&error))?;
            visit(serde_json::from_str(&json)?)
        })
    }

    pub(crate) fn query_mapped_rows<T>(
        &self,
        sql: &str,
        parameters: &Parameters,
        mut map: impl FnMut(&Row<'_>) -> Result<T>,
    ) -> Result<Vec<T>> {
        let mut rows = Vec::new();
        self.visit_query(sql, parameters, |row| {
            rows.push(map(row)?);
            Ok(())
        })?;
        Ok(rows)
    }

    fn visit_query(
        &self,
        sql: &str,
        parameters: &Parameters,
        mut visit: impl FnMut(&Row<'_>) -> Result<()>,
    ) -> Result<()> {
        trace_operation("analysis.database.query", None, || {
            let mut statement = self
                .connection
                .prepare(sql)
                .map_err(|error| convert_database_error(&error))?;
            let mut rows = statement
                .query(collect_parameter_references(parameters).as_slice())
                .map_err(|error| convert_database_error(&error))?;
            while let Some(row) = rows
                .next()
                .map_err(|error| convert_database_error(&error))?
            {
                visit(row)?;
            }
            Ok(())
        })
    }

    /// # Errors
    /// Returns an error when the statement or an input row is invalid.
    pub fn insert_rows(&self, sql: &str, rows: &[Vec<SqlValue>]) -> Result<()> {
        let mut statement = self
            .connection
            .prepare(sql)
            .map_err(|error| convert_database_error(&error))?;
        for row in rows {
            statement
                .execute(duckdb::params_from_iter(row))
                .map_err(|error| convert_database_error(&error))?;
        }
        Ok(())
    }
}

fn collect_parameter_references(parameters: &Parameters) -> Vec<(&str, &dyn ToSql)> {
    parameters
        .iter()
        .map(|(name, value)| (name.as_str(), value as &dyn ToSql))
        .collect()
}

fn is_retryable_error(error: &Error) -> bool {
    [
        "No magic bytes found at end of file",
        "HTTP GET error",
        "Connection error",
        "Transaction conflict",
        "Conflict on",
        "write-write conflict",
    ]
    .iter()
    .any(|marker| error.to_string().contains(marker))
}

pub fn convert_database_error(error: &duckdb::Error) -> Error {
    Error::new(format!("Analysis database operation failed: {error}"))
}
