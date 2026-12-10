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
#[path = "drift/tests.rs"]
mod tests;
