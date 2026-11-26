//! Deterministic drift comparison receipts.
//!
//! Normalization and divergence detection live in `molten-evidence-proof-core`; this shell encodes
//! the comparison receipt as canonical Preserves and hashes it.

pub use molten_evidence_proof_core::drift::AllowedVariance;
pub use molten_evidence_proof_core::drift::ComparisonInput;
pub use molten_evidence_proof_core::drift::Diagnostic;
pub use molten_evidence_proof_core::drift::EvidenceField;
pub use molten_evidence_proof_core::drift::EvidenceSummary;

type IoValue = preserves::IOValue;
type Result<T> = crate::error::Result<T>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Comparison {
    pub decision: String,
    pub workflow: String,
    pub diagnostics: Vec<Diagnostic>,
    pub normalized_fields: Vec<EvidenceField>,
    pub receipt_ref: String,
    pub value: IoValue,
}

pub fn artifact_summary(workflow: &str, artifact: &IoValue) -> Result<EvidenceSummary> {
    let artifact_ref = crate::preserves_rail::canonical_hash(artifact)?;
    Ok(EvidenceSummary {
        workflow: workflow.to_string(),
        fields: vec![EvidenceField {
            path: "artifact-ref".to_string(),
            value: artifact_ref,
            is_ref: true,
        }],
    })
}

pub fn compare(input: &ComparisonInput) -> Result<Comparison> {
    let assessment = molten_evidence_proof_core::drift::assess(input).map_err(crate::proofs::evidence_failure)?;
    let value = comparison_value(
        &assessment.workflow,
        &assessment.decision,
        &assessment.diagnostics,
        &assessment.normalized_fields,
    )?;
    let receipt_ref = crate::preserves_rail::canonical_hash(&value)?;
    Ok(Comparison {
        decision: assessment.decision,
        workflow: assessment.workflow,
        diagnostics: assessment.diagnostics,
        normalized_fields: assessment.normalized_fields,
        receipt_ref,
        value,
    })
}

pub fn comparison_value(
    workflow: &str,
    decision: &str,
    diagnostics: &[Diagnostic],
    normalized_fields: &[EvidenceField],
) -> Result<IoValue> {
    molten_evidence_proof_core::drift::validate_comparison_parts(workflow, decision, diagnostics, normalized_fields)
        .map_err(crate::proofs::evidence_failure)?;
    Ok(record("deterministic-drift-comparison-v1", vec![
        string(molten_evidence_proof_core::drift::DRIFT_COMPARISON_SCHEMA),
        record("decision", vec![string(decision)]),
        record("workflow", vec![string(workflow)]),
        record("normalized-fields", vec![crate::preserves_rail::sequence(
            normalized_fields.iter().map(field_value).collect(),
        )]),
        record("diagnostics", vec![crate::preserves_rail::sequence(
            diagnostics.iter().map(diagnostic_value).collect(),
        )]),
        record("checks", vec![crate::preserves_rail::sequence(vec![
            check_value("canonical-ref-comparison", "pass"),
            check_value("declared-variance-only", if decision == "deny" { "deny" } else { "pass" }),
            check_value("retry-does-not-mask-drift", "pass"),
        ])]),
    ]))
}

fn record(label: &'static str, fields: Vec<IoValue>) -> IoValue {
    crate::preserves_rail::record(label, fields)
}

fn string(value: impl AsRef<str>) -> IoValue {
    crate::preserves_rail::string(value)
}

fn check_value(name: &'static str, state: &'static str) -> IoValue {
    record("check", vec![string(name), string(state)])
}

fn field_value(field: &EvidenceField) -> IoValue {
    record("field", vec![
        record("path", vec![string(&field.path)]),
        record("value", vec![string(&field.value)]),
        record("ref", vec![crate::preserves_rail::bool_value(field.is_ref)]),
    ])
}

fn diagnostic_value(diagnostic: &Diagnostic) -> IoValue {
    record("drift", vec![
        record("path", vec![string(&diagnostic.path)]),
        record("kind", vec![string(&diagnostic.kind)]),
        record("left", vec![string(&diagnostic.left)]),
        record("right", vec![string(&diagnostic.right)]),
    ])
}

#[cfg(test)]
mod tests {
    include!("drift/parts/tests/p000/body.rs");
}
