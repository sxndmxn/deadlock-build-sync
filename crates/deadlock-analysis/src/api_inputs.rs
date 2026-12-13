//! The API inputs of a production run: build tag assets and ability order statistics.
//!
//! The first build of a run requests them and records them in the run directory.
//! Only an incomplete run retries failed requests. A completed run reuses the recorded outcomes.

use std::collections::BTreeMap;
use std::path::Path;

use deadlock_data::{Error, Result, atomic_write_json, read_json};
use deadlock_input::DeadlockApi;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::refresh_configuration::RunPaths;

/// The record file in the `raw` directory of a run.
pub const API_INPUTS_FILE: &str = "api-inputs.json";
pub const DEVELOPMENT_INPUTS_FILE: &str = "development-ability-inputs.json";
const ABILITY_MINIMUM_MATCHES: u32 = 10;
const ABILITY_REQUEST_THREADS: usize = 4;

/// One ability order request: the hero and the items that its players must own.
pub type AbilityRequest = (u64, Vec<u64>);

#[derive(Debug, Default, Deserialize, Serialize)]
struct RecordedInputs {
    build_tags: Option<Vec<Value>>,
    ability_orders: Vec<AbilityOrderRecord>,
}

#[derive(Debug, Deserialize, Serialize)]
struct AbilityOrderRecord {
    hero_id: u64,
    item_ids: Vec<u64>,
    #[serde(flatten)]
    outcome: AbilityOutcome,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(tag = "status", content = "rows", rename_all = "snake_case")]
enum AbilityOutcome {
    Succeeded(Vec<Value>),
    Failed,
}

/// The build tag assets and the ability order rows of each request.
#[derive(Debug, Default)]
pub struct ApiInputs {
    build_tags: Option<Vec<Value>>,
    ability_orders: BTreeMap<AbilityRequest, AbilityOutcome>,
    changed: bool,
}

impl ApiInputs {
    #[cfg(test)]
    pub fn from_orders(hero_id: u64, rows: Vec<Value>) -> Self {
        Self {
            ability_orders: BTreeMap::from([(
                (hero_id, Vec::new()),
                AbilityOutcome::Succeeded(rows),
            )]),
            ..Self::default()
        }
    }

    /// Reads the record of a run. A run without a record has no inputs yet.
    ///
    /// # Errors
    /// Returns an error when the record exists and is malformed.
    pub fn load(paths: &RunPaths) -> Result<Self> {
        Self::read(&paths.raw.join(API_INPUTS_FILE))
    }

    pub(crate) fn read(path: &Path) -> Result<Self> {
        if !path.is_file() {
            return Ok(Self::default());
        }
        let recorded: RecordedInputs = serde_json::from_value(read_json(path)?)
            .map_err(|error| Error::new(format!("Malformed {API_INPUTS_FILE}: {error}")))?;
        Self::from_record(recorded)
    }

    fn from_record(recorded: RecordedInputs) -> Result<Self> {
        let mut ability_orders = BTreeMap::new();
        for record in recorded.ability_orders {
            let key = (record.hero_id, record.item_ids);
            if ability_orders.insert(key, record.outcome).is_some() {
                return Err(Error::new(
                    "Duplicate ability order request. Use a new --run-id",
                ));
            }
        }
        Ok(Self {
            build_tags: recorded.build_tags,
            ability_orders,
            changed: false,
        })
    }

    /// Writes the record when new inputs were added since the load.
    ///
    /// # Errors
    /// Returns an error when the write fails.
    pub fn save(&self, paths: &RunPaths) -> Result<()> {
        self.write(&paths.raw.join(API_INPUTS_FILE))
    }

    pub(crate) fn write(&self, path: &Path) -> Result<()> {
        if !self.changed && path.is_file() {
            return Ok(());
        }
        atomic_write_json(path, &serde_json::to_value(self.recorded_inputs())?)
    }

    fn recorded_inputs(&self) -> RecordedInputs {
        RecordedInputs {
            build_tags: self.build_tags.clone(),
            ability_orders: self
                .ability_orders
                .iter()
                .map(|((hero_id, item_ids), outcome)| AbilityOrderRecord {
                    hero_id: *hero_id,
                    item_ids: item_ids.clone(),
                    outcome: outcome.clone(),
                })
                .collect(),
        }
    }

    /// # Errors
    /// Returns an error when the build tags were neither recorded nor requested.
    pub fn build_tags(&self) -> Result<&[Value]> {
        self.build_tags
            .as_deref()
            .ok_or_else(|| Error::new("Build tag assets were not requested"))
    }

    /// Returns the recorded rows of a request, or no rows.
    #[must_use]
    pub fn ability_rows(&self, request: &AbilityRequest) -> &[Value] {
        match self.ability_orders.get(request) {
            Some(AbilityOutcome::Succeeded(rows)) => rows,
            _ => &[],
        }
    }

    /// A completed run keeps its original failures. Only an incomplete run retries them.
    #[must_use]
    pub fn missing_requests(
        &self,
        requests: &[AbilityRequest],
        completed: bool,
    ) -> Vec<AbilityRequest> {
        requests
            .iter()
            .filter(|request| match self.ability_orders.get(*request) {
                None => true,
                Some(AbilityOutcome::Failed) => !completed,
                Some(AbilityOutcome::Succeeded(_)) => false,
            })
            .cloned()
            .collect()
    }

    pub fn failed_heroes(&self, requests: &[AbilityRequest]) -> std::collections::BTreeSet<u64> {
        requests
            .iter()
            .filter_map(|request| {
                matches!(
                    self.ability_orders.get(request),
                    Some(AbilityOutcome::Failed)
                )
                .then_some(request.0)
            })
            .collect()
    }

    #[must_use]
    pub const fn has_build_tags(&self) -> bool {
        self.build_tags.is_some()
    }

    pub(crate) fn validate_orders(&mut self, assets: &[Value]) {
        for ((hero, _), outcome) in &mut self.ability_orders {
            let AbilityOutcome::Succeeded(rows) = outcome else {
                continue;
            };
            let allowed = deadlock_guides::hero_ability_ids(*hero, assets);
            rows.retain(|row| {
                row["abilities"].as_array().is_some_and(|order| {
                    order
                        .iter()
                        .all(|id| id.as_u64().is_some_and(|id| allowed.contains(&id)))
                })
            });
        }
    }

    /// Adds requested inputs to the record.
    pub fn record(&mut self, requested: RequestedInputs) {
        if let Some(tags) = requested.build_tags {
            self.build_tags = Some(tags);
            self.changed = true;
        }
        if !requested.ability_orders.is_empty() {
            self.ability_orders.extend(requested.ability_orders);
            self.changed = true;
        }
    }
}

/// Inputs that one request round returned.
#[derive(Debug, Default)]
pub struct RequestedInputs {
    pub build_tags: Option<Vec<Value>>,
    ability_orders: BTreeMap<AbilityRequest, AbilityOutcome>,
}

/// Requests the build tags, when asked, and the ability orders of the requests.
///
/// # Errors
/// Returns an error when a request fails after its retries.
pub fn request_inputs(
    api: &mut DeadlockApi,
    build_tags: bool,
    requests: &[AbilityRequest],
    since: i64,
) -> Result<RequestedInputs> {
    let build_tags = if build_tags {
        Some(api.build_tags()?)
    } else {
        None
    };
    if !requests.is_empty() {
        eprintln!("Requesting ability orders for {} builds", requests.len());
    }
    Ok(RequestedInputs {
        build_tags,
        ability_orders: request_ability_orders(api, requests, since)?,
    })
}

/// Requests the ability orders from several threads.
///
/// An uncached request takes about 1 s. The client still starts at most one request
/// in each request interval, so the threads do not increase the request rate.
///
/// A failed request leaves the ability order of its build unset and prints a warning.
/// The build keeps its items. When every request fails, the API is unavailable and the
/// run stops.
fn request_ability_orders(
    api: &DeadlockApi,
    requests: &[AbilityRequest],
    since: i64,
) -> Result<BTreeMap<AbilityRequest, AbilityOutcome>> {
    let outcomes = std::thread::scope(|scope| {
        let threads = (0..ABILITY_REQUEST_THREADS)
            .map(|first| {
                let assigned = requests
                    .iter()
                    .skip(first)
                    .step_by(ABILITY_REQUEST_THREADS)
                    .cloned()
                    .collect::<Vec<_>>();
                scope.spawn(move || {
                    assigned
                        .into_iter()
                        .map(|(hero_id, items)| {
                            let rows = api.ability_order_stats(
                                hero_id,
                                since,
                                ABILITY_MINIMUM_MATCHES,
                                &items,
                            );
                            ((hero_id, items), rows)
                        })
                        .collect::<Vec<_>>()
                })
            })
            .collect::<Vec<_>>();
        let mut outcomes = Vec::with_capacity(requests.len());
        for thread in threads {
            outcomes.extend(
                thread
                    .join()
                    .map_err(|_| Error::new("Ability order requests stopped unexpectedly"))?,
            );
        }
        Ok::<_, Error>(outcomes)
    })?;
    collect_orders(outcomes)
}

fn collect_orders(
    outcomes: Vec<(AbilityRequest, Result<Vec<Value>>)>,
) -> Result<BTreeMap<AbilityRequest, AbilityOutcome>> {
    let requests = outcomes.len();
    let mut rows = BTreeMap::new();
    let mut failures = 0_usize;
    for (request, outcome) in outcomes {
        match outcome {
            Ok(value) => {
                rows.insert(request, AbilityOutcome::Succeeded(value));
            }
            Err(error) => {
                failures += 1;
                rows.insert(request.clone(), AbilityOutcome::Failed);
                eprintln!(
                    "Warning: no ability order for hero {} with items {:?}: {error}",
                    request.0, request.1
                );
            }
        }
    }
    if failures > 0 && failures == requests {
        return Err(Error::new(format!(
            "All {failures} ability order requests failed"
        )));
    }
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn remove_foreign_and_non_signature_abilities() {
        let request = (1, vec![]);
        let mut inputs = ApiInputs::from_orders(
            1,
            vec![
                json!({"abilities":[1,2,3,4]}),
                json!({"abilities":[1,2,3,5]}),
                json!({"abilities":[1,2,3,6]}),
            ],
        );
        let assets = (1..=6)
            .map(|id| {
                let hero = if id == 5 { 2 } else { 1 };
                let kind = if id == 6 { "passive" } else { "signature" };
                json!({"id": id, "hero": hero, "type": "ability", "ability_type": kind})
            })
            .collect::<Vec<_>>();
        inputs.validate_orders(&assets);
        assert_eq!(
            inputs.ability_rows(&request),
            [json!({"abilities":[1,2,3,4]})]
        );
    }

    #[test]
    fn retry_only_failures_after_a_partial_checkpoint() -> Result<()> {
        let failed = (2, vec![42]);
        let requests = [(1, vec![]), failed.clone()];
        let mut inputs = ApiInputs::default();
        inputs.record(RequestedInputs {
            build_tags: None,
            ability_orders: collect_orders(vec![
                (requests[0].clone(), Ok(vec![])),
                (failed.clone(), Err(Error::new("Request timeout"))),
            ])?,
        });
        let record = serde_json::to_value(inputs.recorded_inputs())?;
        let mut resumed = ApiInputs::from_record(serde_json::from_value(record.clone())?)?;
        assert_eq!(resumed.failed_heroes(&requests), [2].into());
        assert!(resumed.missing_requests(&requests, true).is_empty());
        assert_eq!(serde_json::to_value(resumed.recorded_inputs())?, record);
        assert_eq!(
            resumed.missing_requests(&requests, false),
            std::slice::from_ref(&failed)
        );
        resumed.record(RequestedInputs {
            build_tags: None,
            ability_orders: collect_orders(vec![(
                failed.clone(),
                Ok(vec![json!({"matches":20})]),
            )])?,
        });
        assert!(resumed.failed_heroes(&requests).is_empty());
        assert!(resumed.missing_requests(&requests, false).is_empty());
        assert_eq!(resumed.ability_rows(&failed), [json!({"matches":20})]);
        assert!(collect_orders(vec![(failed, Err(Error::new("Request timeout")))]).is_err());
        Ok(())
    }
}
