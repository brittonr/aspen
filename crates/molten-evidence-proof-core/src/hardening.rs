//! Testing-hardening receipts: boundary coverage, the evidence matrix, CI test runs, tamper
//! matrices, Hegel counterexamples, replay smoke, nextest profile partitions and CLI
//! receipt-first gates. Every receipt is evidence only; rendered output is a diagnostic view.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
mod encode;
mod gates;
mod mapping;
mod model;
mod profiles;
mod receipts;
mod vocabulary;

pub use gates::build_boundary_coverage_gate;
pub use gates::build_evidence_matrix_manifest;
pub use model::BoundaryCoverageExemptionInput;
pub use model::BoundaryCoverageGate;
pub use model::BoundaryCoverageGateInput;
pub use model::BoundaryObservationInput;
pub use model::BoundaryRequirementInput;
pub use model::CiTestCounts;
pub use model::CiTestRunInput;
pub use model::CiTestRunReceipt;
pub use model::CliReceiptFirstGate;
pub use model::CliReceiptFirstInput;
pub use model::EvidenceMatrixEntryInput;
pub use model::EvidenceMatrixExemptionInput;
pub use model::EvidenceMatrixInput;
pub use model::EvidenceMatrixManifest;
pub use model::HegelCounterexampleFixture;
pub use model::HegelCounterexampleInput;
pub use model::HegelPromotionInput;
pub use model::NextestProfileMatrix;
pub use model::NextestProfileMatrixInput;
pub use model::ReplaySmokeGate;
pub use model::ReplaySmokeInput;
pub use model::ReplaySmokeRunInput;
pub use model::SemanticProfileInput;
pub use model::TamperCaseInput;
pub use model::TamperFamilyInput;
pub use model::TamperMatrix;
pub use model::TamperMatrixInput;
pub use profiles::build_nextest_profile_matrix;
pub use profiles::catalog::JUNIT_ARTIFACT;
pub use profiles::catalog::ProfileRowInput;
pub use profiles::catalog::reviewed_nextest_profile_rows;
pub use profiles::catalog::semantic_profile_row;
pub use receipts::build_cli_receipt_first_gate;
pub use receipts::build_hegel_counterexample_fixture;
pub use receipts::build_hegel_promotion_record;
pub use receipts::build_tamper_matrix;
pub use receipts::junit::build_ci_test_run_receipt;
pub use receipts::rerun::build_replay_smoke_gate;
pub use vocabulary::DECISION_DENY;
pub use vocabulary::DECISION_PASS;
pub use vocabulary::DIAGNOSTIC_VIEW_CAVEAT;
pub use vocabulary::EVIDENCE_ONLY_CAVEAT;
pub use vocabulary::NEXTEST_ALL_FILTER;
pub use vocabulary::REQUIRED_SEMANTIC_PROFILES;
pub use vocabulary::REQUIRED_TAMPER_MUTATIONS;
pub use vocabulary::is_placeholder_ref;

#[cfg(test)]
mod tests;
