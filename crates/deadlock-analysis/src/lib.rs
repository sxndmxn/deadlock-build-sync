#![forbid(unsafe_code)]
#![deny(warnings)]

mod api_inputs;
mod build_assembly;
mod build_evaluation;
mod build_variants;
mod counter_items;
mod experiments;

pub use ridge_logistic::CoefficientEstimate;
mod database;
mod extraction;
mod hero_assembly;
mod hero_build_production;
mod item_effects;
mod item_imbues;
mod item_statistics;
mod landmarks;
#[cfg(feature = "reference-checks")]
pub mod reference_checks;
mod refresh;
mod refresh_configuration;
mod ridge_logistic;
mod run_inputs;
mod run_manifest;
mod run_study;
mod sources;
mod sql_resources;

pub use build_assembly::{DEFAULT_SCORING, ItemScoring};
pub use build_variants::{VariantCandidate, VariantGate, VariantSelection};
pub use experiments::{
    AgreementPair, BuildStability, ConditionResult, CounterResult, EffectModel, EnemyHeroResult,
    EnemyHeroStudy, EnemyHeroTest, FractionResult, Interaction, ItemEffectRow, LabelHalves,
    LandmarkAgreement, ModelResult, PlaceboResult, ScoringResult, VariantCandidateReport,
    VariantContrast, WindowEvidence, compare_effect_models, compare_item_scoring,
    compare_key_item_signal, compare_scoring_by_landmark, compare_scoring_pair,
    compare_situational_signal, compare_training_fractions, compare_variant_agreement,
    compare_variant_contrasts, estimate_counter_interactions, estimate_enemy_item_counters,
    estimate_split_item_effects, explain_variant_candidates, measure_build_stability,
    measure_counter_placebo, measure_counter_windows, measure_label_halves, measure_label_placebo,
    measure_pair_placebo,
};
pub use hero_assembly::{AssemblyContext, HeroAssembly, HeroVariant};
pub use hero_build_production::produce_hero_builds;
pub use item_effects::{DEFAULT_PENALTIES, EffectPenalties};
pub use refresh::{ExtractedRun, extract_run};
pub use refresh_configuration::{CohortRecord, ExtractionResources, RefreshRequest, RunPaths};
pub use run_manifest::{
    EXTRACTION_SQL_SHA256, ExtractionRecord, MANIFEST_SCHEMA_VERSION, RunManifest, SourceRecord,
};
pub use run_study::RunStudy;
pub use sources::SOURCE_FILES;
