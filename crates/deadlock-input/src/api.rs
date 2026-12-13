use deadlock_data::{Patch, Result};
use serde_json::Value;

use crate::api_analytics;
use crate::api_assets;
use crate::api_options::ApiOptions;
use crate::api_patch;
use crate::api_session::ApiSession;

#[derive(Debug)]
pub struct DeadlockApi {
    session: ApiSession,
}

impl DeadlockApi {
    /// # Errors
    /// Returns an error for invalid connection settings or source boundaries.
    pub fn new(options: ApiOptions) -> Result<Self> {
        Ok(Self {
            session: ApiSession::new(options)?,
        })
    }

    /// # Errors
    /// Returns an error when the requested client version is unavailable.
    pub fn resolve_client_version(&mut self) -> Result<u64> {
        self.session.resolve_client_version()
    }

    /// # Errors
    /// Returns an error for unavailable or malformed build tag assets.
    pub fn build_tags(&mut self) -> Result<Vec<Value>> {
        api_assets::build_tags(&mut self.session)
    }

    /// # Errors
    /// Returns an error when the patch feed has no valid current patch.
    pub fn current_patch(&mut self) -> Result<Patch> {
        api_patch::current_patch(&self.session)
    }

    /// # Errors
    /// Returns an error when the API supplies an empty or invalid active hero list.
    pub fn active_hero_ids(&mut self) -> Result<std::collections::BTreeSet<u64>> {
        let mut parameters = self.session.asset_parameters()?;
        parameters.insert("only_active".into(), true.into());
        let rows = self.session.get("/v1/assets/heroes", parameters)?;
        Ok(api_assets::select_active_heroes(&rows)?
            .into_keys()
            .collect())
    }

    /// # Errors
    /// Returns an error when the versioned item assets are unavailable.
    pub fn item_assets(&mut self) -> Result<Vec<Value>> {
        let parameters = self.session.asset_parameters()?;
        crate::api_session::object_rows(self.session.get("/v1/assets/items", parameters)?, "Item")
    }

    /// Returns ability order statistics. A non-empty `item_ids` limits them to players who own
    /// these items.
    ///
    /// # Errors
    /// Returns an error for invalid query boundaries or unavailable statistics.
    pub fn ability_order_stats(
        &self,
        hero_id: u64,
        minimum_timestamp: i64,
        minimum_matches: u32,
        item_ids: &[u64],
    ) -> Result<Vec<Value>> {
        api_analytics::ability_order_stats(
            &self.session,
            hero_id,
            minimum_timestamp,
            minimum_matches,
            item_ids,
        )
    }
}
