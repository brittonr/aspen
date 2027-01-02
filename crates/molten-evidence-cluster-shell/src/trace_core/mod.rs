//! Requirement traceability, receipt-backed coverage and proof composition.
//!
//! The derivations live in `molten-evidence-proof-core`; spec and JUnit scanning stay in the CLI
//! (`crates/molten-cli/src/cli/ops/traceability`). This shell keeps the `IOValue` signatures and
//! value-carrying types its callers use.

mod core_inputs {
    mod part1 {
        pub use molten_evidence_proof_core::conformance::AggregateInput;
        pub use molten_evidence_proof_core::conformance::CoverageExemption;
        pub use molten_evidence_proof_core::conformance::CoverageInput;
        pub use molten_evidence_proof_core::conformance::DenyPathCaseInput;
        pub use molten_evidence_proof_core::conformance::DenyPathMatrixInput;
        pub use molten_evidence_proof_core::conformance::LayerInput;
        pub use molten_evidence_proof_core::conformance::LayeredInput;
        pub use molten_evidence_proof_core::conformance::ObligationInput;
        pub use molten_evidence_proof_core::conformance::RequirementInput;
        pub use molten_evidence_proof_core::conformance::SpecSource;
    }

    mod part2 {
        pub use molten_evidence_proof_core::conformance::CompatibilityArtifactInput;
        pub use molten_evidence_proof_core::conformance::TargetPresence;
        pub use molten_evidence_proof_core::conformance::TraceabilityEntry;
        pub use molten_evidence_proof_core::conformance::TraceabilityInput;
        pub use molten_evidence_proof_core::conformance::TraceabilitySummary;
        pub use molten_evidence_proof_core::conformance::VerificationArtifact;
        pub use molten_evidence_proof_core::conformance::VerificationReadback;
        pub use molten_evidence_proof_core::conformance::VerificationReadbackEntry;
        pub use molten_evidence_proof_core::conformance::VerificationRunInput;
        pub use molten_evidence_proof_core::conformance::compatibility_artifact;
    }

    pub use self::part1::*;
    pub use self::part2::*;
}

mod aliases {
    use super::*;

    pub type TraceabilityManifest = molten_evidence_proof_core::conformance::TraceabilityManifest<IoValue>;
    pub type VerificationRunReceipt = molten_evidence_proof_core::conformance::VerificationRunReceipt<IoValue>;
    pub type ReceiptCoverageSource = molten_evidence_proof_core::conformance::ReceiptCoverageSource<IoValue>;
    pub type AggregateManifest = molten_evidence_proof_core::conformance::AggregateManifest<IoValue>;
    pub type LayeredManifest = molten_evidence_proof_core::conformance::LayeredManifest<IoValue>;
    pub type DenyPathMatrix = molten_evidence_proof_core::conformance::DenyPathMatrix<IoValue>;
}

mod ops {
    mod tracking {
        use super::super::*;

        pub fn requirements_from_sources(sources: &[SpecSource]) -> Result<Vec<RequirementInput>> {
            kernel(molten_evidence_proof_core::conformance::requirements_from_sources(sources))
        }

        pub fn build_traceability_manifest(input: &TraceabilityInput) -> Result<TraceabilityManifest> {
            kernel(molten_evidence_proof_core::conformance::build_traceability_manifest(input))?.try_map_value(unpack)
        }

        pub fn traceability_gate_value(manifest: &TraceabilityManifest) -> Result<IoValue> {
            unpack(kernel(molten_evidence_proof_core::conformance::traceability_gate_value(manifest))?)
        }

        pub fn render_summary(summary: &TraceabilitySummary) -> Result<String> {
            kernel(molten_evidence_proof_core::conformance::render_summary(summary))
        }

        pub fn build_verification_run_receipt(input: &VerificationRunInput) -> Result<VerificationRunReceipt> {
            kernel(molten_evidence_proof_core::conformance::build_verification_run_receipt(input))?
                .try_map_value(unpack)
        }

        pub fn parse_verification_run_receipt(value: &IoValue) -> Result<VerificationRunReceipt> {
            let value_packed = crate::proofs::packed(value)?;
            kernel(molten_evidence_proof_core::conformance::parse_verification_run_receipt(&value_packed))?
                .try_map_value(|_| Ok(value.clone()))
        }

        // r[impl molten.testing.receipt_driven_traceability.coverage_derivation]
        pub fn coverage_from_verification_receipts(sources: &[ReceiptCoverageSource]) -> Result<Vec<CoverageInput>> {
            let packed_sources = sources
                .iter()
                .map(|source| {
                    Ok(molten_evidence_proof_core::conformance::ReceiptCoverageSource {
                        value: crate::proofs::packed(&source.value)?,
                        target_exists: source.target_exists,
                    })
                })
                .collect::<Result<Vec<_>>>()?;
            kernel(molten_evidence_proof_core::conformance::coverage_from_verification_receipts(&packed_sources))
        }

        pub fn merge_coverage_inputs(inputs: Vec<CoverageInput>) -> Result<Vec<CoverageInput>> {
            kernel(molten_evidence_proof_core::conformance::merge_coverage_inputs(inputs))
        }
    }

    mod composition {
        use super::super::*;

        pub fn build_aggregate_manifest(input: &AggregateInput) -> Result<AggregateManifest> {
            kernel(molten_evidence_proof_core::conformance::build_aggregate_manifest(input))?.try_map_value(unpack)
        }

        /// Extracts requirement coverage from a passing aggregate proof manifest. A denied
        /// manifest, or one carrying any diagnostic, yields a typed
        /// `aggregate-proof-denied` divergence instead of coverage.
        // r[impl molten.evidence_gates.layered_proof_sound_composition]
        pub fn coverage_from_aggregate_manifest(
            manifest: &AggregateManifest,
            target_presence: TargetPresence,
        ) -> Result<Vec<CoverageInput>> {
            kernel(molten_evidence_proof_core::conformance::coverage_from_aggregate_manifest(manifest, target_presence))
        }

        pub fn build_layered_manifest(input: &LayeredInput) -> Result<LayeredManifest> {
            kernel(molten_evidence_proof_core::conformance::build_layered_manifest(input))?.try_map_value(unpack)
        }

        pub fn build_deny_path_matrix(input: &DenyPathMatrixInput) -> Result<DenyPathMatrix> {
            kernel(molten_evidence_proof_core::conformance::build_deny_path_matrix(input))?.try_map_value(unpack)
        }

        pub fn build_verification_readback(manifest: &TraceabilityManifest) -> Result<VerificationReadback> {
            kernel(molten_evidence_proof_core::conformance::build_verification_readback(manifest))
        }

        pub fn render_verification_readback(readback: &VerificationReadback) -> Result<String> {
            kernel(molten_evidence_proof_core::conformance::render_verification_readback(readback))
        }
    }

    pub use self::composition::*;
    pub use self::tracking::*;
}

pub use self::aliases::*;
pub use self::core_inputs::*;
pub use self::ops::*;

type IoValue = preserves::IOValue;
type Result<T> = molten_node_host::error::Result<T>;

fn kernel<T>(result: molten_evidence_proof_core::denial::Result<T>) -> Result<T> {
    result.map_err(crate::proofs::kernel_failure)
}

fn unpack(value: molten_preserves_core::model::PackedValue) -> Result<IoValue> {
    crate::proofs::unpacked(&value)
}

#[cfg(test)]
mod tests;
