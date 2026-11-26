//! Testing-hardening receipts.
//!
//! The gates live in `molten-evidence-proof-core`; this shell keeps the `IOValue` receipt types
//! its callers use.

pub use molten_evidence_proof_core::hardening::BoundaryCoverageExemptionInput;
pub use molten_evidence_proof_core::hardening::BoundaryCoverageGateInput;
pub use molten_evidence_proof_core::hardening::BoundaryObservationInput;
pub use molten_evidence_proof_core::hardening::BoundaryRequirementInput;
pub use molten_evidence_proof_core::hardening::CiTestCounts;
pub use molten_evidence_proof_core::hardening::CiTestRunInput;
pub use molten_evidence_proof_core::hardening::CliReceiptFirstInput;
pub use molten_evidence_proof_core::hardening::EvidenceMatrixEntryInput;
pub use molten_evidence_proof_core::hardening::EvidenceMatrixExemptionInput;
pub use molten_evidence_proof_core::hardening::EvidenceMatrixInput;
pub use molten_evidence_proof_core::hardening::HegelCounterexampleInput;
pub use molten_evidence_proof_core::hardening::HegelPromotionInput;
pub use molten_evidence_proof_core::hardening::NextestProfileMatrixInput;
pub use molten_evidence_proof_core::hardening::ReplaySmokeInput;
pub use molten_evidence_proof_core::hardening::ReplaySmokeRunInput;
pub use molten_evidence_proof_core::hardening::SemanticProfileInput;
pub use molten_evidence_proof_core::hardening::TamperCaseInput;
pub use molten_evidence_proof_core::hardening::TamperFamilyInput;
pub use molten_evidence_proof_core::hardening::TamperMatrixInput;
pub use molten_evidence_proof_core::hardening::is_placeholder_ref;
pub use molten_evidence_proof_core::hardening::reviewed_nextest_profile_rows;

type IoValue = preserves::IOValue;
type Result<T> = crate::error::Result<T>;

pub type BoundaryCoverageGate = molten_evidence_proof_core::hardening::BoundaryCoverageGate<IoValue>;
pub type EvidenceMatrixManifest = molten_evidence_proof_core::hardening::EvidenceMatrixManifest<IoValue>;
pub type CiTestRunReceipt = molten_evidence_proof_core::hardening::CiTestRunReceipt<IoValue>;
pub type TamperMatrix = molten_evidence_proof_core::hardening::TamperMatrix<IoValue>;
pub type HegelCounterexampleFixture = molten_evidence_proof_core::hardening::HegelCounterexampleFixture<IoValue>;
pub type ReplaySmokeGate = molten_evidence_proof_core::hardening::ReplaySmokeGate<IoValue>;
pub type NextestProfileMatrix = molten_evidence_proof_core::hardening::NextestProfileMatrix<IoValue>;
pub type CliReceiptFirstGate = molten_evidence_proof_core::hardening::CliReceiptFirstGate<IoValue>;

fn kernel<T>(result: molten_evidence_proof_core::error::Result<T>) -> Result<T> {
    result.map_err(crate::evidence::evidence_failure)
}

fn unpack(value: molten_preserves_core::model::PackedValue) -> Result<IoValue> {
    crate::evidence::unpacked(&value)
}

pub fn build_boundary_coverage_gate(input: &BoundaryCoverageGateInput) -> Result<BoundaryCoverageGate> {
    kernel(molten_evidence_proof_core::hardening::build_boundary_coverage_gate(input))?.try_map_value(unpack)
}

pub fn build_evidence_matrix_manifest(input: &EvidenceMatrixInput) -> Result<EvidenceMatrixManifest> {
    kernel(molten_evidence_proof_core::hardening::build_evidence_matrix_manifest(input))?.try_map_value(unpack)
}

pub fn build_ci_test_run_receipt(input: &CiTestRunInput) -> Result<CiTestRunReceipt> {
    kernel(molten_evidence_proof_core::hardening::build_ci_test_run_receipt(input))?.try_map_value(unpack)
}

pub fn build_tamper_matrix(input: &TamperMatrixInput) -> Result<TamperMatrix> {
    kernel(molten_evidence_proof_core::hardening::build_tamper_matrix(input))?.try_map_value(unpack)
}

pub fn build_hegel_counterexample_fixture(input: &HegelCounterexampleInput) -> Result<HegelCounterexampleFixture> {
    kernel(molten_evidence_proof_core::hardening::build_hegel_counterexample_fixture(input))?.try_map_value(unpack)
}

pub fn build_hegel_promotion_record(input: &HegelPromotionInput) -> Result<CiTestRunReceipt> {
    kernel(molten_evidence_proof_core::hardening::build_hegel_promotion_record(input))?.try_map_value(unpack)
}

pub fn build_replay_smoke_gate(input: &ReplaySmokeInput) -> Result<ReplaySmokeGate> {
    kernel(molten_evidence_proof_core::hardening::build_replay_smoke_gate(input))?.try_map_value(unpack)
}

pub fn build_nextest_profile_matrix(input: &NextestProfileMatrixInput) -> Result<NextestProfileMatrix> {
    kernel(molten_evidence_proof_core::hardening::build_nextest_profile_matrix(input))?.try_map_value(unpack)
}

pub fn build_cli_receipt_first_gate(input: &CliReceiptFirstInput) -> Result<CliReceiptFirstGate> {
    kernel(molten_evidence_proof_core::hardening::build_cli_receipt_first_gate(input))?.try_map_value(unpack)
}

#[cfg(test)]
mod tests {
    const DECISION_DENY: &str = molten_evidence_proof_core::hardening::DECISION_DENY;
    const DECISION_PASS: &str = molten_evidence_proof_core::hardening::DECISION_PASS;
    const EVIDENCE_ONLY_CAVEAT: &str = molten_evidence_proof_core::hardening::EVIDENCE_ONLY_CAVEAT;
    const JUNIT_ARTIFACT: &str = molten_evidence_proof_core::hardening::JUNIT_ARTIFACT;
    const NEXTEST_ALL_FILTER: &str = molten_evidence_proof_core::hardening::NEXTEST_ALL_FILTER;

    type ProfileRowInput<'a> = molten_evidence_proof_core::hardening::ProfileRowInput<'a>;

    fn semantic_profile_row(input: ProfileRowInput<'_>) -> SemanticProfileInput {
        molten_evidence_proof_core::hardening::semantic_profile_row(input)
    }

    fn required_semantic_profiles() -> &'static [&'static str] {
        molten_evidence_proof_core::hardening::REQUIRED_SEMANTIC_PROFILES
    }

    fn required_tamper_mutations() -> &'static [&'static str] {
        molten_evidence_proof_core::hardening::REQUIRED_TAMPER_MUTATIONS
    }

    include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/testing/parts/hardening/tests/m000/p000/body.rs"));
    include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/testing/parts/hardening/tests/m000/p001/body.rs"));
    include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/testing/parts/hardening/tests/m000/p002/body.rs"));
}
