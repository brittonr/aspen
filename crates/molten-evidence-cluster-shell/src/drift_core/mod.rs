//! Deterministic drift comparison receipts.
//!
//! Normalization, divergence detection and the receipt encoding live in
//! `molten-evidence-proof-core`; this shell keeps the `IOValue` signatures its callers use.

pub use molten_evidence_proof_core::drift::AllowedVariance;
pub use molten_evidence_proof_core::drift::ComparisonInput;
pub use molten_evidence_proof_core::drift::Diagnostic;
pub use molten_evidence_proof_core::drift::ReceiptField;
pub use molten_evidence_proof_core::drift::ReceiptSummary;

type IoValue = preserves::IOValue;
type Result<T> = molten_node_host::error::Result<T>;

pub type Comparison = molten_evidence_proof_core::drift::Comparison<IoValue>;

pub fn artifact_summary(workflow: &str, artifact: &IoValue) -> Result<ReceiptSummary> {
    Ok(molten_evidence_proof_core::drift::artifact_summary(workflow, &crate::proofs::packed(artifact)?))
}

pub fn compare(input: &ComparisonInput) -> Result<Comparison> {
    let comparison = molten_evidence_proof_core::drift::compare(input).map_err(crate::proofs::kernel_failure)?;
    comparison.try_map_value(|value| crate::proofs::unpacked(&value))
}

pub fn comparison_value(
    workflow: &str,
    decision: &str,
    diagnostics: &[Diagnostic],
    normalized_fields: &[ReceiptField],
) -> Result<IoValue> {
    let value = molten_evidence_proof_core::drift::comparison_value(workflow, decision, diagnostics, normalized_fields);
    crate::proofs::unpacked(&value.map_err(crate::proofs::kernel_failure)?)
}

#[cfg(test)]
mod tests;
