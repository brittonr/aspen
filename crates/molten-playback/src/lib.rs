//! Deterministic replay fixture, effect-log validation, freshness,
//! divergence explanation, coverage matrix, rollup, and evidence indexing for Aspen.

#![forbid(unsafe_code)]
#![cfg_attr(molten_nightly, feature(register_tool))]
#![cfg_attr(molten_nightly, register_tool(tigerstyle))]

#[path = "records/catalog.rs"]
mod catalog;
#[path = "analysis/diagnostics.rs"]
mod diagnostics;
#[path = "records/effectlog.rs"]
mod effectlog;
#[path = "records/fields.rs"]
mod fields;
#[path = "records/prefix.rs"]
mod head;
#[path = "journal.rs"]
mod history;
mod isolate;
#[path = "analysis/mismatch.rs"]
mod mismatch;
#[path = "analysis/explain.rs"]
mod narrative;
#[path = "analysis/freshness.rs"]
mod recency;
#[path = "records/parts.rs"]
mod segments;
#[path = "fixture.rs"]
mod specimen;
#[path = "analysis/coverage.rs"]
mod table;
pub mod quarantine {
    pub use crate::isolate::*;
}
#[path = "analysis/aggregate.rs"]
mod aggregate;
#[path = "wal_quarantine/mod.rs"]
mod badlog;
mod lineage;
#[path = "summary.rs"]
mod overview;
#[path = "records/receipts.rs"]
mod receipts;
mod types;

use self::aggregate::*;
pub use self::catalog::index_replay_evidence;
pub use self::catalog::rollup_replay_receipts;
use self::catalog::*;
use self::diagnostics::*;
pub use self::effectlog::ConsumedEffect;
pub use self::effectlog::EFFECT_LOG_VALIDATION_SCHEMA;
pub use self::effectlog::EffectLogEntry;
pub use self::effectlog::EffectLogValidation;
pub use self::effectlog::EffectLogValidationInput;
pub use self::effectlog::validate_effect_log;
use self::effectlog::*;
use self::fields::*;
use self::head::*;
use self::history::*;
pub use self::isolate::QUARANTINE_CAPSULE_RECORD_LABEL;
pub use self::isolate::QUARANTINE_CAPSULE_SCHEMA_V1;
pub use self::isolate::QuarantineBaselineRefs;
pub use self::isolate::QuarantineCapsuleInspection;
pub use self::isolate::WAL_QUARANTINE_RECORD_LABEL;
pub use self::isolate::WAL_QUARANTINE_SCHEMA_V1;
pub use self::isolate::WalQuarantineInput;
pub use self::isolate::WalQuarantineReason;
pub use self::isolate::WalQuarantineRecord;
pub use self::isolate::build_wal_quarantine_record;
pub use self::isolate::inspect_quarantine_capsule_value;
pub use self::isolate::parse_wal_quarantine_record;
pub use self::lineage::COMMIT_DERIVATION_DOMAIN_V1;
pub use self::lineage::COMMIT_DERIVATION_SCHEMA_V1;
pub use self::lineage::MAX_TRACE_PARENT_TREES;
pub use self::lineage::MOLTEN_TRACE_DERIVATION_MODE;
pub use self::lineage::MOLTEN_TRACE_RECIPE_DOMAIN_V1;
pub use self::lineage::MOLTEN_TRACE_TOOL_CLOSURE_DOMAIN_V1;
pub use self::lineage::MoltenTraceDerivationV1;
pub use self::lineage::TraceDerivationError;
pub use self::lineage::compute_mantle_commit_derivation_id;
pub use self::lineage::compute_tool_closure_digest;
pub use self::lineage::compute_trace_recipe_digest;
pub use self::lineage::is_canonical_blake3_hex;
use self::mismatch::*;
pub use self::narrative::ReplayExplainReceipt;
pub use self::narrative::ReplayPrefixManifest;
pub use self::narrative::ReplayPrefixReceipt;
pub use self::narrative::compare_replay_prefix_manifests;
pub use self::narrative::explain_replay_comparison_value;
use self::narrative::*;
pub use self::overview::ReplayBoundaryRef;
pub use self::overview::ReplayComparisonReceipt;
pub use self::overview::ReplayTraceSummary;
pub use self::overview::compare_replay_fixture_values;
pub use self::overview::compare_replay_summaries;
pub use self::overview::replay_summary_from_fixture_record_value;
use self::overview::*;
pub use self::receipts::chaos_schedule_receipt;
pub use self::receipts::deterministic_integration_receipt;
pub use self::receipts::trace_privacy_receipt;
use self::receipts::*;
pub use self::recency::ReplayFreshnessInput;
pub use self::recency::ReplayFreshnessReceipt;
pub use self::recency::ReplayRunIdentity;
pub use self::recency::replay_freshness_catalog_terms;
pub use self::recency::validate_release_replay_freshness;
pub use self::recency::validate_replay_freshness;
use self::recency::*;
use self::segments::*;
pub use self::specimen::record_fixture_value;
pub use self::specimen::replay_snapshot_manifest_bundle_with;
pub use self::specimen::tampered_fixture_record_value;
pub use self::specimen::verify_fixture_record_value;
pub use self::specimen::verify_fixture_value;
use self::specimen::*;
pub use self::table::COVERAGE_MATRIX_SCHEMA;
pub use self::table::CoverageEligibility;
pub use self::table::CoverageMatrix;
pub use self::table::CoverageRow;
pub use self::table::validate_coverage_matrix;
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
