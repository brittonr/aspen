//! Deterministic drift comparison: two evidence summaries of one workflow must agree on every field
//! that is not a declared, explicitly volatile variance. The first unexplained difference denies.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
mod intake;
mod receipt;

pub use receipt::*;

use crate::denial::*;

pub const DRIFT_COMPARISON_SCHEMA: &str = "molten.testing.deterministic-drift.comparison.v1";
pub const MAX_DRIFT_FIELDS: usize = 512;
pub const MAX_DRIFT_VARIANCES: usize = 128;
const _: () = assert!(MAX_DRIFT_FIELDS > 0);
const _: () = assert!(MAX_DRIFT_VARIANCES > 0);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReceiptField {
    pub path: String,
    pub value: String,
    pub is_ref: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReceiptSummary {
    pub workflow: String,
    pub fields: Vec<ReceiptField>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AllowedVariance {
    pub path: String,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComparisonInput {
    pub left: ReceiptSummary,
    pub right: ReceiptSummary,
    pub allowed_variances: Vec<AllowedVariance>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    pub path: String,
    pub kind: String,
    pub left: String,
    pub right: String,
}

/// The comparison decision before it is encoded as a canonical receipt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Assessment {
    pub decision: String,
    pub workflow: String,
    pub diagnostics: Vec<Diagnostic>,
    pub normalized_fields: Vec<ReceiptField>,
}

/// Normalizes both summaries and reports the first unexplained divergence, if any.
// r[impl molten.evidence_gates.no_std_evidence_proof_kernel]
pub fn assess(input: &ComparisonInput) -> Result<Assessment> {
    let normalized = intake::normalize_input(input)?;
    let diagnostics = first_divergence(&normalized)?;
    let decision = if diagnostics.is_empty() { "pass" } else { "deny" }.to_owned();
    Ok(Assessment {
        decision,
        workflow: normalized.workflow,
        diagnostics,
        normalized_fields: normalized.left_fields.into_values().collect(),
    })
}

/// Validates the parts of a comparison receipt before they are encoded.
pub fn validate_comparison_parts(parts: &ComparisonParts<'_>) -> Result<()> {
    crate::refs::require_non_empty(parts.workflow, molten_preserves_core::view::FieldLabel("drift workflow"))?;
    validate_decision(parts.decision)?;
    ensure_bound("drift normalized field count", parts.normalized_fields.len())?;
    for field in parts.normalized_fields {
        intake::validate_field(field)?;
    }
    ensure_bound("drift diagnostic count", parts.diagnostics.len())?;
    for diagnostic in parts.diagnostics {
        crate::refs::require_non_empty(
            &diagnostic.path,
            molten_preserves_core::view::FieldLabel("drift diagnostic path"),
        )?;
        crate::refs::require_non_empty(
            &diagnostic.kind,
            molten_preserves_core::view::FieldLabel("drift diagnostic kind"),
        )?;
    }
    debug_assert!(parts.normalized_fields.len() <= MAX_DRIFT_FIELDS);
    debug_assert!(parts.diagnostics.len() <= MAX_DRIFT_FIELDS);
    Ok(())
}

fn ensure_bound(label: &str, count: usize) -> Result<()> {
    if count > MAX_DRIFT_FIELDS {
        Err(KernelError::invalid(format!("{label} {count} exceeds bound {MAX_DRIFT_FIELDS}")))
    } else {
        Ok(())
    }
}

fn validate_decision(decision: &str) -> Result<()> {
    match decision {
        "pass" | "deny" => Ok(()),
        other => Err(KernelError::invalid(format!("unsupported drift decision {other}; expected pass or deny"))),
    }
}

fn first_divergence(normalized: &intake::NormalizedInput) -> Result<Vec<Diagnostic>> {
    let mut paths = alloc::collections::BTreeSet::new();
    paths.extend(normalized.left_fields.keys().cloned());
    paths.extend(normalized.right_fields.keys().cloned());
    for path in paths {
        if normalized.variances.contains_key(&path) {
            continue;
        }
        if let Some(found) = field_divergence(&path, &normalized.left_fields, &normalized.right_fields)? {
            return Ok(vec![found]);
        }
    }
    Ok(Vec::new())
}

fn field_divergence(
    path: &str,
    left_fields: &alloc::collections::BTreeMap<String, ReceiptField>,
    right_fields: &alloc::collections::BTreeMap<String, ReceiptField>,
) -> Result<Option<Diagnostic>> {
    match (left_fields.get(path), right_fields.get(path)) {
        (Some(left), Some(right)) if left.is_ref != right.is_ref => Ok(Some(diagnostic(DiagnosticDraft {
            path,
            kind: "field-kind-drift",
            left: &left.is_ref.to_string(),
            right: &right.is_ref.to_string(),
        }))),
        (Some(left), Some(right)) if left.value != right.value => Ok(Some(diagnostic(DiagnosticDraft {
            path,
            kind: "value-drift",
            left: &left.value,
            right: &right.value,
        }))),
        (Some(_), Some(_)) => Ok(None),
        (Some(left), None) => Ok(Some(diagnostic(DiagnosticDraft {
            path,
            kind: "missing-right-field",
            left: &left.value,
            right: "<missing>",
        }))),
        (None, Some(right)) => Ok(Some(diagnostic(DiagnosticDraft {
            path,
            kind: "missing-left-field",
            left: "<missing>",
            right: &right.value,
        }))),
        (None, None) => Err(KernelError::invalid(format!("drift path {path} disappeared during comparison"))),
    }
}

struct DiagnosticDraft<'a> {
    path: &'a str,
    kind: &'a str,
    left: &'a str,
    right: &'a str,
}

fn diagnostic(draft: DiagnosticDraft<'_>) -> Diagnostic {
    Diagnostic {
        path: draft.path.to_owned(),
        kind: draft.kind.to_owned(),
        left: draft.left.to_owned(),
        right: draft.right.to_owned(),
    }
}

#[cfg(test)]
mod tests;
