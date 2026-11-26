//! Requirement traceability, receipt-backed coverage and proof composition.
//!
//! The derivations live in `molten-evidence-proof-core`; spec and JUnit scanning stay in the CLI
//! (`src/cli/ops/parts/traceability`). This shell keeps the `IOValue` signatures and value-carrying
//! types its callers use.

pub use molten_evidence_proof_core::traceability::AggregateProofInput;
pub use molten_evidence_proof_core::traceability::CoverageExemption;
pub use molten_evidence_proof_core::traceability::CoverageInput;
pub use molten_evidence_proof_core::traceability::DenyPathCaseInput;
pub use molten_evidence_proof_core::traceability::DenyPathMatrixInput;
pub use molten_evidence_proof_core::traceability::LayeredProofInput;
pub use molten_evidence_proof_core::traceability::ProofLayerInput;
pub use molten_evidence_proof_core::traceability::ProofObligationInput;
pub use molten_evidence_proof_core::traceability::ProofReadback;
pub use molten_evidence_proof_core::traceability::ProofReadbackEntry;
pub use molten_evidence_proof_core::traceability::RequirementInput;
pub use molten_evidence_proof_core::traceability::SpecSource;
pub use molten_evidence_proof_core::traceability::TraceabilityEntry;
pub use molten_evidence_proof_core::traceability::TraceabilityInput;
pub use molten_evidence_proof_core::traceability::TraceabilitySummary;
pub use molten_evidence_proof_core::traceability::VerificationEvidence;
pub use molten_evidence_proof_core::traceability::VerificationRunInput;
pub use molten_evidence_proof_core::traceability::compatibility_evidence;

type IoValue = preserves::IOValue;
type Result<T> = crate::error::Result<T>;

pub type TraceabilityManifest = molten_evidence_proof_core::traceability::TraceabilityManifest<IoValue>;
pub type VerificationRunReceipt = molten_evidence_proof_core::traceability::VerificationRunReceipt<IoValue>;
pub type ReceiptCoverageSource = molten_evidence_proof_core::traceability::ReceiptCoverageSource<IoValue>;
pub type AggregateProofManifest = molten_evidence_proof_core::traceability::AggregateProofManifest<IoValue>;
pub type LayeredProofManifest = molten_evidence_proof_core::traceability::LayeredProofManifest<IoValue>;
pub type DenyPathMatrix = molten_evidence_proof_core::traceability::DenyPathMatrix<IoValue>;

fn kernel<T>(result: molten_evidence_proof_core::error::Result<T>) -> Result<T> {
    result.map_err(crate::evidence::evidence_failure)
}

fn unpack(value: molten_preserves_core::model::PackedValue) -> Result<IoValue> {
    crate::evidence::unpacked(&value)
}

pub fn requirements_from_sources(sources: &[SpecSource]) -> Result<Vec<RequirementInput>> {
    kernel(molten_evidence_proof_core::traceability::requirements_from_sources(sources))
}

pub fn build_traceability_manifest(input: &TraceabilityInput) -> Result<TraceabilityManifest> {
    kernel(molten_evidence_proof_core::traceability::build_traceability_manifest(input))?.try_map_value(unpack)
}

pub fn traceability_gate_value(manifest: &TraceabilityManifest) -> Result<IoValue> {
    unpack(kernel(molten_evidence_proof_core::traceability::traceability_gate_value(manifest))?)
}

pub fn render_summary(summary: &TraceabilitySummary) -> Result<String> {
    kernel(molten_evidence_proof_core::traceability::render_summary(summary))
}

pub fn build_verification_run_receipt(input: &VerificationRunInput) -> Result<VerificationRunReceipt> {
    kernel(molten_evidence_proof_core::traceability::build_verification_run_receipt(input))?.try_map_value(unpack)
}

pub fn parse_verification_run_receipt(value: &IoValue) -> Result<VerificationRunReceipt> {
    let value_packed = crate::evidence::packed(value)?;
    kernel(molten_evidence_proof_core::traceability::parse_verification_run_receipt(&value_packed))?
        .try_map_value(|_| Ok(value.clone()))
}

// r[impl molten.testing.receipt_driven_traceability.coverage_derivation]
pub fn coverage_from_verification_receipts(sources: &[ReceiptCoverageSource]) -> Result<Vec<CoverageInput>> {
    let packed_sources = sources
        .iter()
        .map(|source| {
            Ok(molten_evidence_proof_core::traceability::ReceiptCoverageSource {
                value: crate::evidence::packed(&source.value)?,
                target_exists: source.target_exists,
            })
        })
        .collect::<Result<Vec<_>>>()?;
    kernel(molten_evidence_proof_core::traceability::coverage_from_verification_receipts(&packed_sources))
}

pub fn merge_coverage_inputs(inputs: Vec<CoverageInput>) -> Result<Vec<CoverageInput>> {
    kernel(molten_evidence_proof_core::traceability::merge_coverage_inputs(inputs))
}

pub fn build_aggregate_proof_manifest(input: &AggregateProofInput) -> Result<AggregateProofManifest> {
    kernel(molten_evidence_proof_core::traceability::build_aggregate_proof_manifest(input))?.try_map_value(unpack)
}

/// Extracts requirement coverage from a passing aggregate proof manifest. A denied manifest, or one
/// carrying any diagnostic, yields a typed `aggregate-proof-denied` divergence instead of coverage.
// r[impl molten.evidence_gates.layered_proof_sound_composition]
pub fn coverage_from_aggregate_proof(
    manifest: &AggregateProofManifest,
    target_exists: bool,
) -> Result<Vec<CoverageInput>> {
    kernel(molten_evidence_proof_core::traceability::coverage_from_aggregate_proof(manifest, target_exists))
}

pub fn build_layered_proof_manifest(input: &LayeredProofInput) -> Result<LayeredProofManifest> {
    kernel(molten_evidence_proof_core::traceability::build_layered_proof_manifest(input))?.try_map_value(unpack)
}

pub fn build_deny_path_matrix(input: &DenyPathMatrixInput) -> Result<DenyPathMatrix> {
    kernel(molten_evidence_proof_core::traceability::build_deny_path_matrix(input))?.try_map_value(unpack)
}

pub fn build_proof_readback(manifest: &TraceabilityManifest) -> Result<ProofReadback> {
    kernel(molten_evidence_proof_core::traceability::build_proof_readback(manifest))
}

pub fn render_proof_readback(readback: &ProofReadback) -> Result<String> {
    kernel(molten_evidence_proof_core::traceability::render_proof_readback(readback))
}

#[cfg(test)]
mod tests {
    type OrderedMap<K, V> = std::collections::BTreeMap<K, V>;
    type MoltenError = crate::error::Failure;

    fn verification_run_receipt_value(
        input: &VerificationRunInput,
        decision: &str,
        diagnostics: &[String],
    ) -> Result<IoValue> {
        let value =
            molten_evidence_proof_core::traceability::verification_run_receipt_value(input, decision, diagnostics);
        unpack(kernel(value)?)
    }

    fn required_deny_classes() -> &'static [&'static str] {
        molten_evidence_proof_core::traceability::REQUIRED_DENY_CLASSES
    }

    fn layer_cycles(by_id: &OrderedMap<String, &ProofLayerInput>) -> Result<Vec<String>> {
        kernel(molten_evidence_proof_core::traceability::layer_cycles(by_id))
    }

    fn record(label: &'static str, fields: Vec<IoValue>) -> IoValue {
        crate::preserves_rail::record(label, fields)
    }

    fn sequence(values: Vec<IoValue>) -> IoValue {
        crate::preserves_rail::sequence(values)
    }

    fn string(value: impl AsRef<str>) -> IoValue {
        crate::preserves_rail::string(value)
    }

    include!("traceability/parts/tests/p000/body.rs");
    include!("traceability/parts/tests/p001/body.rs");
    include!("traceability/parts/tests/p002/body.rs");
    include!("traceability/parts/tests/p003/body.rs");

    /// The kernel's verification-run receipt is byte-identical to the receipt the shell built with
    /// the rail's `IOValue` builders before the extraction.
    // r[verify molten.evidence_gates.no_std_evidence_proof_kernel]
    #[test]
    fn verification_run_receipt_bytes_match_the_rail_encoding() {
        let input = VerificationRunInput {
            requirement_id: REQUIREMENT_ID.to_string(),
            coverage_kind: "negative".to_string(),
            target: "negative-target".to_string(),
            argv: vec!["cargo".to_string(), "test".to_string()],
            profile_ref: local_ref("profile"),
            toolchain_refs: vec![local_ref("toolchain")],
            exit_status: -3,
            stdout_ref: local_ref("stdout"),
            stderr_ref: local_ref("stderr"),
            artifact_refs: vec![local_ref("artifact")],
        };
        let receipt = build_verification_run_receipt(&input).expect("receipt");
        let strings = |values: &[String]| sequence(values.iter().map(string).collect());
        let expected = record("verification-run-receipt-v1", vec![
            string("molten.testing.verification-run-receipt.v1"),
            record("decision", vec![string("deny")]),
            record("requirement", vec![string(REQUIREMENT_ID)]),
            record("coverage-kind", vec![string("negative")]),
            record("target", vec![string("negative-target")]),
            record("argv", vec![strings(&input.argv)]),
            record("profile", vec![string(&input.profile_ref)]),
            record("toolchains", vec![strings(&input.toolchain_refs)]),
            record("exit-status", vec![IoValue::new(-3_i64)]),
            record("stdout", vec![string(&input.stdout_ref)]),
            record("stderr", vec![string(&input.stderr_ref)]),
            record("artifacts", vec![strings(&input.artifact_refs)]),
            record("diagnostics", vec![sequence(Vec::new())]),
        ]);
        assert_eq!(
            crate::preserves_rail::canonical_bytes(&receipt.value).expect("kernel bytes"),
            crate::preserves_rail::canonical_bytes(&expected).expect("rail bytes")
        );
    }
}
