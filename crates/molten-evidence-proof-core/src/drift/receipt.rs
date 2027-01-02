//! The canonical drift comparison receipt.

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// The validated inputs required to encode a canonical drift comparison receipt.
#[derive(Debug, Clone, Copy)]
pub struct ComparisonParts<'a> {
    pub workflow: &'a str,
    pub decision: &'a str,
    pub diagnostics: &'a [Diagnostic],
    pub normalized_fields: &'a [ReceiptField],
}

/// A drift decision with its canonical receipt `V`: packed in the kernel, `IOValue` in the shell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Comparison<V = molten_preserves_core::model::PackedValue> {
    pub decision: String,
    pub workflow: String,
    pub diagnostics: Vec<Diagnostic>,
    pub normalized_fields: Vec<ReceiptField>,
    pub receipt_ref: String,
    pub value: V,
}

impl<V> Comparison<V> {
    /// The same comparison with its canonical value converted by `map`.
    pub fn try_map_value<W, E>(self, map: impl FnOnce(V) -> Result<W, E>) -> Result<Comparison<W>, E> {
        Ok(Comparison {
            decision: self.decision,
            workflow: self.workflow,
            diagnostics: self.diagnostics,
            normalized_fields: self.normalized_fields,
            receipt_ref: self.receipt_ref,
            value: map(self.value)?,
        })
    }
}

/// A summary whose one field is the artifact's canonical ref, not its rendered text.
pub fn artifact_summary(workflow: &str, artifact: &molten_preserves_core::model::PackedValue) -> ReceiptSummary {
    ReceiptSummary {
        workflow: workflow.to_owned(),
        fields: vec![ReceiptField {
            path: "artifact-ref".to_owned(),
            value: molten_preserves_core::build::canonical_hash(artifact),
            is_ref: true,
        }],
    }
}

/// Compares two summaries and encodes the decision as a canonical receipt.
// r[impl molten.evidence_gates.no_std_evidence_proof_kernel]
pub fn compare(input: &ComparisonInput) -> Result<Comparison> {
    let assessment = assess(input)?;
    let value = comparison_value(&ComparisonParts {
        workflow: &assessment.workflow,
        decision: &assessment.decision,
        diagnostics: &assessment.diagnostics,
        normalized_fields: &assessment.normalized_fields,
    })?;
    Ok(Comparison {
        decision: assessment.decision,
        workflow: assessment.workflow,
        diagnostics: assessment.diagnostics,
        normalized_fields: assessment.normalized_fields,
        receipt_ref: molten_preserves_core::build::canonical_hash(&value),
        value,
    })
}

pub fn comparison_value(parts: &ComparisonParts<'_>) -> Result<molten_preserves_core::model::PackedValue> {
    validate_comparison_parts(parts)?;
    debug_assert!(!parts.workflow.trim().is_empty());
    debug_assert!(matches!(parts.decision, "pass" | "deny"));
    let check = |name: &str, state: &str| {
        molten_preserves_core::build::record("check", vec![
            molten_preserves_core::build::string(name),
            molten_preserves_core::build::string(state),
        ])
    };
    Ok(molten_preserves_core::build::record("deterministic-drift-comparison-v1", vec![
        molten_preserves_core::build::string(DRIFT_COMPARISON_SCHEMA),
        tagged("decision", molten_preserves_core::build::string(parts.decision)),
        tagged("workflow", molten_preserves_core::build::string(parts.workflow)),
        tagged(
            "normalized-fields",
            molten_preserves_core::build::sequence(parts.normalized_fields.iter().map(field_value).collect()),
        ),
        tagged(
            "diagnostics",
            molten_preserves_core::build::sequence(parts.diagnostics.iter().map(diagnostic_value).collect()),
        ),
        tagged(
            "checks",
            molten_preserves_core::build::sequence(vec![
                check("canonical-ref-comparison", "pass"),
                check("declared-variance-only", if parts.decision == "deny" { "deny" } else { "pass" }),
                check("retry-does-not-mask-drift", "pass"),
            ]),
        ),
    ]))
}

/// `<label field>`.
fn tagged(label: &str, field: molten_preserves_core::model::PackedValue) -> molten_preserves_core::model::PackedValue {
    molten_preserves_core::build::record(label, vec![field])
}

fn field_value(field: &ReceiptField) -> molten_preserves_core::model::PackedValue {
    molten_preserves_core::build::record("field", vec![
        tagged("path", molten_preserves_core::build::string(&field.path)),
        tagged("value", molten_preserves_core::build::string(&field.value)),
        tagged(
            "ref",
            molten_preserves_core::build::bool_value(molten_preserves_core::build::BooleanAtom::from(field.is_ref)),
        ),
    ])
}

fn diagnostic_value(diagnostic: &Diagnostic) -> molten_preserves_core::model::PackedValue {
    molten_preserves_core::build::record("drift", vec![
        tagged("path", molten_preserves_core::build::string(&diagnostic.path)),
        tagged("kind", molten_preserves_core::build::string(&diagnostic.kind)),
        tagged("left", molten_preserves_core::build::string(&diagnostic.left)),
        tagged("right", molten_preserves_core::build::string(&diagnostic.right)),
    ])
}
