//! Deterministic drift comparison: two evidence summaries of one workflow must agree on every field
//! that is not a declared, explicitly volatile variance. The first unexplained difference denies.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
mod intake;
mod receipt;

pub use receipt::Comparison;
pub use receipt::artifact_summary;
pub use receipt::compare;
pub use receipt::comparison_value;

use crate::denial::*;

pub const DRIFT_COMPARISON_SCHEMA: &str = "molten.testing.deterministic-drift.comparison.v1";
pub const MAX_DRIFT_FIELDS: usize = 512;
pub const MAX_DRIFT_VARIANCES: usize = 128;
const _: () = assert!(MAX_DRIFT_FIELDS > 0);
const _: () = assert!(MAX_DRIFT_VARIANCES > 0);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EvidenceField {
    pub path: String,
    pub value: String,
    pub is_ref: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EvidenceSummary {
    pub workflow: String,
    pub fields: Vec<EvidenceField>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AllowedVariance {
    pub path: String,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComparisonInput {
    pub left: EvidenceSummary,
    pub right: EvidenceSummary,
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
    pub normalized_fields: Vec<EvidenceField>,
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
pub fn validate_comparison_parts(
    workflow: &str,
    decision: &str,
    diagnostics: &[Diagnostic],
    normalized_fields: &[EvidenceField],
) -> Result<()> {
    intake::validate_text("workflow", workflow)?;
    validate_decision(decision)?;
    ensure_bound("drift normalized field count", normalized_fields.len())?;
    for field in normalized_fields {
        intake::validate_field(field)?;
    }
    ensure_bound("drift diagnostic count", diagnostics.len())?;
    for diagnostic in diagnostics {
        intake::validate_text("diagnostic path", &diagnostic.path)?;
        intake::validate_text("diagnostic kind", &diagnostic.kind)?;
    }
    Ok(())
}

fn ensure_bound(label: &str, count: usize) -> Result<()> {
    if count > MAX_DRIFT_FIELDS {
        Err(EvidenceError::invalid(format!("{label} {count} exceeds bound {MAX_DRIFT_FIELDS}")))
    } else {
        Ok(())
    }
}

fn validate_decision(decision: &str) -> Result<()> {
    match decision {
        "pass" | "deny" => Ok(()),
        other => Err(EvidenceError::invalid(format!("unsupported drift decision {other}; expected pass or deny"))),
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
    left_fields: &alloc::collections::BTreeMap<String, EvidenceField>,
    right_fields: &alloc::collections::BTreeMap<String, EvidenceField>,
) -> Result<Option<Diagnostic>> {
    match (left_fields.get(path), right_fields.get(path)) {
        (Some(left), Some(right)) if left.is_ref != right.is_ref => {
            Ok(Some(diagnostic(path, "field-kind-drift", &left.is_ref.to_string(), &right.is_ref.to_string())))
        }
        (Some(left), Some(right)) if left.value != right.value => {
            Ok(Some(diagnostic(path, "value-drift", &left.value, &right.value)))
        }
        (Some(_), Some(_)) => Ok(None),
        (Some(left), None) => Ok(Some(diagnostic(path, "missing-right-field", &left.value, "<missing>"))),
        (None, Some(right)) => Ok(Some(diagnostic(path, "missing-left-field", "<missing>", &right.value))),
        (None, None) => Err(EvidenceError::invalid(format!("drift path {path} disappeared during comparison"))),
    }
}

fn diagnostic(path: &str, kind: &str, left: &str, right: &str) -> Diagnostic {
    Diagnostic {
        path: path.to_owned(),
        kind: kind.to_owned(),
        left: left.to_owned(),
        right: right.to_owned(),
    }
}

#[cfg(test)]
mod tests;
