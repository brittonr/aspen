//! Deterministic replay fixture, effect-log validation, freshness,
//! divergence explanation, coverage matrix, rollup, and evidence indexing for Aspen.

#![forbid(unsafe_code)]
#![cfg_attr(molten_nightly, feature(register_tool))]
#![cfg_attr(molten_nightly, register_tool(tigerstyle))]

mod coverage;
mod diagnostics;
mod divergence;
mod effectlog;
mod explain;
mod fields;
mod fixture;
mod freshness;
mod index;
mod journal;
mod parts;
mod prefix;
mod receipts;
mod rollup;
mod summary;
mod types;

pub use self::coverage::COVERAGE_MATRIX_SCHEMA;
pub use self::coverage::CoverageEligibility;
pub use self::coverage::CoverageMatrix;
pub use self::coverage::CoverageRow;
pub use self::coverage::validate_coverage_matrix;
use self::diagnostics::*;
use self::divergence::*;
pub use self::effectlog::ConsumedEffect;
pub use self::effectlog::EFFECT_LOG_VALIDATION_SCHEMA;
pub use self::effectlog::EffectLogEntry;
pub use self::effectlog::EffectLogValidation;
pub use self::effectlog::EffectLogValidationInput;
pub use self::effectlog::validate_effect_log;
use self::effectlog::*;
pub use self::explain::ReplayExplainReceipt;
pub use self::explain::ReplayPrefixManifest;
pub use self::explain::ReplayPrefixReceipt;
pub use self::explain::compare_replay_prefix_manifests;
pub use self::explain::explain_replay_comparison_value;
use self::explain::*;
use self::fields::*;
pub use self::fixture::record_fixture_value;
pub use self::fixture::replay_snapshot_manifest_bundle_with;
pub use self::fixture::tampered_fixture_record_value;
pub use self::fixture::verify_fixture_record_value;
pub use self::fixture::verify_fixture_value;
use self::fixture::*;
pub use self::freshness::ReplayFreshnessInput;
pub use self::freshness::ReplayFreshnessReceipt;
pub use self::freshness::ReplayRunIdentity;
pub use self::freshness::replay_freshness_catalog_terms;
pub use self::freshness::validate_release_replay_freshness;
pub use self::freshness::validate_replay_freshness;
use self::freshness::*;
pub use self::index::index_replay_evidence;
pub use self::index::rollup_replay_receipts;
use self::index::*;
use self::journal::*;
use self::parts::*;
use self::prefix::*;
pub use self::receipts::chaos_schedule_receipt;
pub use self::receipts::deterministic_integration_receipt;
pub use self::receipts::trace_privacy_receipt;
use self::receipts::*;
use self::rollup::*;
pub use self::summary::ReplayBoundaryRef;
pub use self::summary::ReplayComparisonReceipt;
pub use self::summary::ReplayTraceSummary;
pub use self::summary::compare_replay_fixture_values;
pub use self::summary::compare_replay_summaries;
pub use self::summary::replay_summary_from_fixture_record_value;
use self::summary::*;
pub use self::types::ChaosScheduleInput;
pub use self::types::ChaosScheduleReceipt;
pub use self::types::DEFAULT_FIXED_V1_CHUNK_SIZE;
pub use self::types::DeterministicIntegrationInput;
pub use self::types::DeterministicIntegrationReceipt;
pub use self::types::PlaybackChunkPut;
pub use self::types::PlaybackChunkRangeRead;
pub use self::types::PlaybackChunkStore;
pub use self::types::ReplayDivergenceKind;
pub use self::types::ReplayFixtureRecord;
pub use self::types::ReplayFixtureVariant;
pub use self::types::ReplayIndexInput;
pub use self::types::ReplayIndexReceipt;
pub use self::types::ReplayRollupInput;
pub use self::types::ReplayRollupReceipt;
pub use self::types::ReplaySnapshotManifestBundle;
pub use self::types::ReplayVerifyReceipt;
pub use self::types::TracePrivacyInput;
pub use self::types::TracePrivacyReceipt;
use self::types::*;

#[cfg(test)]
mod tests;
