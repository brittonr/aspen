//! Requirement traceability: requirements extracted from specs, receipt-backed coverage from
//! verification runs and aggregate proofs, layered proof composition, deny-path matrices, and the
//! traceability manifest and gate.
//!
//! Spec and JUnit scanning stays in the `molten` CLI shell; this kernel derives coverage and
//! decisions from the parsed inputs and emits canonical receipts and diagnostics.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
mod checks;
mod composition;
mod encode;
mod model;
mod tracking;

pub use checks::REQUIRED_DENY_CLASSES;
pub use composition::obligations::build_aggregate_manifest;
pub use composition::obligations::coverage_from_aggregate_manifest;
pub use composition::proofs::AggregateInput;
pub use composition::proofs::AggregateManifest;
pub use composition::proofs::DenyPathCaseInput;
pub use composition::proofs::DenyPathMatrix;
pub use composition::proofs::DenyPathMatrixInput;
pub use composition::proofs::LayerInput;
pub use composition::proofs::LayeredInput;
pub use composition::proofs::LayeredManifest;
pub use composition::proofs::ObligationInput;
pub use composition::proofs::VerificationReadback;
pub use composition::proofs::VerificationReadbackEntry;
pub use composition::refusals::build_deny_path_matrix;
pub use composition::report::build_verification_readback;
pub use composition::report::render_verification_readback;
pub use composition::tiers::LayersById;
pub use composition::tiers::build_layered_manifest;
pub use composition::tiers::layer_cycles;
pub use encode::verification_run_receipt_value;
pub use model::CoverageExemption;
pub use model::CoverageInput;
pub use model::ReceiptCoverageSource;
pub use model::RequirementInput;
pub use model::SpecSource;
pub use model::TargetPresence;
pub use model::TraceabilityEntry;
pub use model::TraceabilityInput;
pub use model::TraceabilityManifest;
pub use model::TraceabilitySummary;
pub use model::VerificationArtifact;
pub use model::VerificationRunInput;
pub use model::VerificationRunReceipt;
pub use tracking::assembly::build_traceability_manifest;
pub use tracking::assembly::render_summary;
pub use tracking::assembly::requirements_from_sources;
pub use tracking::assembly::traceability_gate_value;
pub use tracking::runs::build_verification_run_receipt;
pub use tracking::runs::compatibility_artifact;
pub use tracking::runs::coverage_from_verification_receipts;
pub use tracking::runs::merge_coverage_inputs;
pub use tracking::runs::parse_verification_run_receipt;

#[cfg(test)]
mod tests;
