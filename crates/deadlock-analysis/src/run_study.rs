//! The inputs, folds, and default item effect estimates of one analysis run.
//!
//! Production and research use these same operations for the default models.

use std::cell::OnceCell;
use std::collections::BTreeSet;

use deadlock_data::{Error, Result};

use crate::build_assembly::PurchaseMedians;
use crate::item_effects::{EffectTable, ItemCatalog, LandmarkState, estimate_item_effects};
use crate::landmarks::PHASES;
use crate::refresh_configuration::{ExtractionResources, RunPaths};
use crate::run_inputs::{AssemblyInputs, load_run_inputs};

#[derive(Debug)]
pub struct RunStudy {
    inputs: AssemblyInputs,
    development_effects: OnceCell<EffectTable>,
    all_effects: OnceCell<EffectTable>,
}

impl RunStudy {
    /// Loads the landmark states, the item catalog, and the purchase medians of a run.
    ///
    /// # Errors
    /// Returns an error when the manifest, the analysis database, or a query fails.
    pub fn load(paths: &RunPaths, resources: ExtractionResources) -> Result<Self> {
        Ok(Self::from_inputs(load_run_inputs(paths, resources)?))
    }

    pub(crate) const fn from_inputs(inputs: AssemblyInputs) -> Self {
        Self {
            inputs,
            development_effects: OnceCell::new(),
            all_effects: OnceCell::new(),
        }
    }

    /// The heroes with landmark states in the run.
    #[must_use]
    pub fn hero_ids(&self) -> BTreeSet<u64> {
        self.inputs
            .states
            .iter()
            .map(|state| state.hero_id)
            .collect()
    }

    /// The item effects estimated from all folds, as production estimates them for the
    /// installed builds. The first call fits the models.
    ///
    /// # Errors
    /// Returns an error when a model cannot be fitted.
    pub fn all_effects(&self) -> Result<&EffectTable> {
        if self.all_effects.get().is_none() {
            eprintln!("Estimating item effects from all matches");
            let all = self.inputs.states.iter().collect::<Vec<_>>();
            let effects = estimate_item_effects(&all, self.catalog(), &PHASES)?;
            drop(self.all_effects.set(effects));
        }
        self.all_effects
            .get()
            .ok_or_else(|| Error::new("Item effects of all folds are missing"))
    }

    #[must_use]
    pub const fn catalog(&self) -> &ItemCatalog {
        &self.inputs.catalog
    }

    #[must_use]
    pub const fn development_medians(&self) -> &PurchaseMedians {
        &self.inputs.development_medians
    }

    #[must_use]
    pub const fn medians(&self) -> &PurchaseMedians {
        &self.inputs.medians
    }

    /// All landmark states of the run, in database order.
    #[must_use]
    pub fn states(&self) -> &[LandmarkState] {
        &self.inputs.states
    }

    /// The held-out test states and the development states.
    #[must_use]
    pub fn folds(&self) -> (Vec<&LandmarkState>, Vec<&LandmarkState>) {
        self.inputs.states.iter().partition(|state| state.is_test())
    }

    /// The held-out test states.
    #[must_use]
    pub fn test(&self) -> Vec<&LandmarkState> {
        self.folds().0
    }

    /// The development states: every state outside the test fold.
    #[must_use]
    pub fn development(&self) -> Vec<&LandmarkState> {
        self.states()
            .iter()
            .filter(|state| !state.is_test())
            .collect()
    }

    /// The item effects estimated from the development states, as production estimates them
    /// for the held-out test. The first call fits the models.
    ///
    /// # Errors
    /// Returns an error when a model cannot be fitted.
    pub fn development_effects(&self) -> Result<&EffectTable> {
        if self.development_effects.get().is_none() {
            eprintln!("Estimating item effects from development matches");
            let effects = estimate_item_effects(&self.development(), self.catalog(), &PHASES)?;
            drop(self.development_effects.set(effects));
        }
        self.development_effects
            .get()
            .ok_or_else(|| Error::new("Development item effects are missing"))
    }

    /// The heroes with held-out test states.
    #[must_use]
    pub fn test_hero_ids(&self) -> BTreeSet<u64> {
        self.inputs
            .states
            .iter()
            .filter(|state| state.is_test())
            .map(|state| state.hero_id)
            .collect()
    }
}
