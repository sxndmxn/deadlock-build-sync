#![forbid(unsafe_code)]
#![deny(warnings)]

mod api_inputs;
mod build_assembly;
mod build_evaluation;
mod build_variants;
mod catalog_assets;
mod counter_items;
mod experiments;

mod database;
mod extraction;
mod hero_assembly;
mod hero_build_production;
mod inventory_effects;
mod item_effects;
mod item_imbues;
mod item_statistics;
mod landmarks;
mod refresh;
mod refresh_configuration;
mod ridge_logistic;
mod run_inputs;
mod run_manifest;
mod run_study;
mod sources;
mod sql_resources;

pub use catalog_assets::validate_catalog_assets;
pub use experiments::{
    EffectModel, EnemyHeroResult, EnemyHeroStudy, EnemyHeroTest, Interaction,
    compare_effect_models, compare_item_scoring, compare_key_item_signal,
    compare_scoring_by_landmark, compare_scoring_pair, compare_situational_signal,
    compare_training_fractions, compare_variant_agreement, compare_variant_contrasts,
    estimate_counter_interactions, estimate_enemy_item_counters, estimate_split_item_effects,
    explain_variant_candidates, measure_build_stability, measure_counter_placebo,
    measure_counter_windows, measure_label_halves, measure_label_placebo, measure_pair_placebo,
};
pub use hero_assembly::{AssemblyContext, HeroAssembly};
pub use hero_build_production::produce_hero_builds;
pub use refresh::extract_run;
pub use refresh_configuration::{CohortRecord, ExtractionResources, RefreshRequest, RunPaths};
pub use run_manifest::{
    EXTRACTION_SQL_SHA256, ExtractionRecord, MANIFEST_SCHEMA_VERSION, RunManifest, SourceRecord,
};

pub use build_assembly::{
    AssembledBuild, DEFAULT_SCORING, ItemScoring, PurchaseMedians, assemble_build,
    assemble_fallback_build,
};
pub use build_variants::{
    VariantGate, VariantSelection, assemble_item_variant, explain_item_variants,
    select_item_variants_with_rule,
};
pub use database::{AnalysisDatabase, Parameters};
pub use inventory_effects::InventoryEffects;
pub use item_effects::{
    ALL_HEROES, DEFAULT_PENALTIES, EffectPenalties, EffectTable, HeroLandmarkEffects, ItemAsset,
    ItemCatalog, LandmarkState,
};
pub use item_imbues::{ItemImbues, attach_item_imbues, load_item_imbues};
pub use item_statistics::{HeroItemStatistics, attach_item_statistics, load_item_statistics};
pub use landmarks::PHASES;
pub use ridge_logistic::CoefficientEstimate;
pub use sources::SOURCE_FILES;
