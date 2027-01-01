//! Testing-hardening receipts.
//!
//! The gates live in `molten-evidence-proof-core`; this shell keeps the `IOValue` receipt types
//! its callers use.

mod core_inputs {
    mod part1 {
        pub use molten_evidence_proof_core::hardening::BoundaryCoverageExemptionInput;
        pub use molten_evidence_proof_core::hardening::BoundaryCoverageGateInput;
        pub use molten_evidence_proof_core::hardening::BoundaryObservationInput;
        pub use molten_evidence_proof_core::hardening::BoundaryRequirementInput;
        pub use molten_evidence_proof_core::hardening::CiTestCounts;
        pub use molten_evidence_proof_core::hardening::CiTestRunInput;
        pub use molten_evidence_proof_core::hardening::CliReceiptFirstInput;
        pub use molten_evidence_proof_core::hardening::HegelCounterexampleInput;
        pub use molten_evidence_proof_core::hardening::HegelPromotionInput;
        pub use molten_evidence_proof_core::hardening::MatrixEntryInput;
        pub use molten_evidence_proof_core::hardening::MatrixExemptionInput;
    }

    mod part2 {
        pub use molten_evidence_proof_core::hardening::MatrixInput;
        pub use molten_evidence_proof_core::hardening::NextestProfileMatrixInput;
        pub use molten_evidence_proof_core::hardening::ReplaySmokeInput;
        pub use molten_evidence_proof_core::hardening::ReplaySmokeRunInput;
        pub use molten_evidence_proof_core::hardening::SemanticProfileInput;
        pub use molten_evidence_proof_core::hardening::TamperCaseInput;
        pub use molten_evidence_proof_core::hardening::TamperFamilyInput;
        pub use molten_evidence_proof_core::hardening::TamperMatrixInput;
        pub use molten_evidence_proof_core::hardening::is_placeholder_ref;
        pub use molten_evidence_proof_core::hardening::reviewed_nextest_profile_rows;
    }

    pub use self::part1::*;
    pub use self::part2::*;
}

mod aliases {
    use super::*;

    pub type BoundaryCoverageGate = molten_evidence_proof_core::hardening::BoundaryCoverageGate<IoValue>;
    pub type MatrixManifest = molten_evidence_proof_core::hardening::MatrixManifest<IoValue>;
    pub type CiTestRunReceipt = molten_evidence_proof_core::hardening::CiTestRunReceipt<IoValue>;
    pub type TamperMatrix = molten_evidence_proof_core::hardening::TamperMatrix<IoValue>;
    pub type HegelCounterexampleFixture = molten_evidence_proof_core::hardening::HegelCounterexampleFixture<IoValue>;
    pub type ReplaySmokeGate = molten_evidence_proof_core::hardening::ReplaySmokeGate<IoValue>;
    pub type NextestProfileMatrix = molten_evidence_proof_core::hardening::NextestProfileMatrix<IoValue>;
    pub type CliReceiptFirstGate = molten_evidence_proof_core::hardening::CliReceiptFirstGate<IoValue>;
}

mod builders {
    use super::*;

    pub fn build_boundary_coverage_gate(input: &BoundaryCoverageGateInput) -> Result<BoundaryCoverageGate> {
        kernel(molten_evidence_proof_core::hardening::build_boundary_coverage_gate(input))?.try_map_value(unpack)
    }

    pub fn build_matrix_manifest(input: &MatrixInput) -> Result<MatrixManifest> {
        kernel(molten_evidence_proof_core::hardening::build_matrix_manifest(input))?.try_map_value(unpack)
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
}

pub use self::aliases::*;
pub use self::builders::*;
pub use self::core_inputs::*;

type IoValue = preserves::IOValue;
type Result<T> = molten_node_host::error::Result<T>;

fn kernel<T>(result: molten_evidence_proof_core::denial::Result<T>) -> Result<T> {
    result.map_err(molten_evidence_cluster_shell::proofs::kernel_failure)
}

fn unpack(value: molten_preserves_core::model::PackedValue) -> Result<IoValue> {
    molten_evidence_cluster_shell::proofs::unpacked(&value)
}

#[cfg(test)]
mod tests;
