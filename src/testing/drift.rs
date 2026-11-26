//! Deterministic drift comparison receipts.
//!
//! Normalization, divergence detection and the receipt encoding live in
//! `molten-evidence-proof-core`; this shell keeps the `IOValue` signatures its callers use.

pub use molten_evidence_proof_core::drift::AllowedVariance;
pub use molten_evidence_proof_core::drift::ComparisonInput;
pub use molten_evidence_proof_core::drift::Diagnostic;
pub use molten_evidence_proof_core::drift::EvidenceField;
pub use molten_evidence_proof_core::drift::EvidenceSummary;

type IoValue = preserves::IOValue;
type Result<T> = crate::error::Result<T>;

pub type Comparison = molten_evidence_proof_core::drift::Comparison<IoValue>;

pub fn artifact_summary(workflow: &str, artifact: &IoValue) -> Result<EvidenceSummary> {
    Ok(molten_evidence_proof_core::drift::artifact_summary(workflow, &crate::evidence::packed(artifact)?))
}

pub fn compare(input: &ComparisonInput) -> Result<Comparison> {
    let comparison = molten_evidence_proof_core::drift::compare(input).map_err(crate::evidence::evidence_failure)?;
    comparison.try_map_value(|value| crate::evidence::unpacked(&value))
}

pub fn comparison_value(
    workflow: &str,
    decision: &str,
    diagnostics: &[Diagnostic],
    normalized_fields: &[EvidenceField],
) -> Result<IoValue> {
    let value = molten_evidence_proof_core::drift::comparison_value(workflow, decision, diagnostics, normalized_fields);
    crate::evidence::unpacked(&value.map_err(crate::evidence::evidence_failure)?)
}

#[cfg(test)]
mod tests {
    include!("drift/parts/tests/p000/body.rs");

    /// The kernel's comparison receipt is byte-identical to the receipt the shell built with the
    /// rail's `IOValue` builders before the extraction.
    // r[verify molten.evidence_gates.no_std_evidence_proof_kernel]
    #[test]
    fn comparison_receipt_bytes_match_the_rail_encoding() {
        let bool_value = crate::preserves_rail::bool_value;
        let record = crate::preserves_rail::record;
        let sequence = crate::preserves_rail::sequence;
        let string = |value: &str| crate::preserves_rail::string(value);

        let field = EvidenceField {
            path: "bundle".to_string(),
            value: local_ref("bundle"),
            is_ref: true,
        };
        let kernel = comparison_value(WORKFLOW, "pass", &[], std::slice::from_ref(&field)).expect("comparison value");
        let check = |name: &str| record("check", vec![string(name), string("pass")]);
        let expected = record("deterministic-drift-comparison-v1", vec![
            string(molten_evidence_proof_core::drift::DRIFT_COMPARISON_SCHEMA),
            record("decision", vec![string("pass")]),
            record("workflow", vec![string(WORKFLOW)]),
            record("normalized-fields", vec![sequence(vec![record("field", vec![
                record("path", vec![string("bundle")]),
                record("value", vec![string(&field.value)]),
                record("ref", vec![bool_value(true)]),
            ])])]),
            record("diagnostics", vec![sequence(Vec::new())]),
            record("checks", vec![sequence(vec![
                check("canonical-ref-comparison"),
                check("declared-variance-only"),
                check("retry-does-not-mask-drift"),
            ])]),
        ]);
        assert_eq!(
            crate::preserves_rail::canonical_bytes(&kernel).expect("kernel bytes"),
            crate::preserves_rail::canonical_bytes(&expected).expect("rail bytes")
        );
    }
}
