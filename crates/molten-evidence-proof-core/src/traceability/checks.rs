//! Traceability field vocabularies, ref and text validation, and diagnostic bounds.

use super::model::*;
use crate::denial::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

pub(super) const TRACEABILITY_MANIFEST_SCHEMA: &str = "molten.testing.requirement-traceability.manifest.v1";
pub(super) const TRACEABILITY_GATE_SCHEMA: &str = "molten.testing.requirement-traceability.gate.v1";
pub(super) const VERIFICATION_RUN_RECEIPT_SCHEMA: &str = "molten.testing.verification-run-receipt.v1";
pub(super) const AGGREGATE_PROOF_MANIFEST_SCHEMA: &str = "molten.testing.aggregate-proof-manifest.v1";
pub(super) const LAYERED_PROOF_MANIFEST_SCHEMA: &str = "molten.evidence.layered-proof-manifest.v1";
pub(super) const DENY_PATH_MATRIX_SCHEMA: &str = "molten.evidence.proof-deny-path-matrix.v1";
pub(super) const MAX_REQUIREMENTS: usize = 4096;
pub(super) const MAX_COVERAGE_ITEMS: usize = 4096;
pub(super) const MAX_SUMMARY_LINES: usize = 8192;
pub(super) const MAX_RECEIPT_ARGS: usize = 128;
pub(super) const MAX_RECEIPT_REFS: usize = 256;
pub(super) const MAX_PROOF_OBLIGATIONS: usize = 512;
pub(super) const MAX_PROOF_LAYERS: usize = 128;
pub(super) const MAX_LAYER_DIRECT_DIAGNOSTICS_PER_LAYER: usize = 3;
pub(super) const MAX_LAYER_LINK_DIAGNOSTICS_PER_CHILD: usize = 3;
pub(super) const MAX_DENY_DIRECT_DIAGNOSTICS_PER_CASE: usize = 3;
pub(super) const MAX_EVIDENCE_FIXED_DIAGNOSTICS_PER_ITEM: usize = 9;
const MAX_EXEMPTION_DIAGNOSTICS: usize = 1;
pub(super) const MAX_STATUS_DIAGNOSTICS: usize = 2;
pub(super) const MAX_AGGREGATE_DIAGNOSTICS_PER_OBLIGATION: usize = 3;
const MAX_EVIDENCE_DIAGNOSTICS_PER_ITEM: usize = MAX_RECEIPT_REFS + MAX_EVIDENCE_FIXED_DIAGNOSTICS_PER_ITEM;
pub(super) const MAX_TRACEABILITY_ENTRY_DIAGNOSTICS: usize =
    (MAX_COVERAGE_ITEMS * MAX_EVIDENCE_DIAGNOSTICS_PER_ITEM * 2) + MAX_EXEMPTION_DIAGNOSTICS + MAX_STATUS_DIAGNOSTICS;
pub(super) const VERIFICATION_RUN_RECEIPT_ARITY: u64 = 13;
const _: () = assert!(MAX_REQUIREMENTS > 0);
const _: () = assert!(MAX_COVERAGE_ITEMS >= MAX_REQUIREMENTS);
const _: () = assert!(MAX_SUMMARY_LINES >= MAX_REQUIREMENTS);
const _: () = assert!(MAX_RECEIPT_ARGS > 0);
const _: () = assert!(MAX_RECEIPT_REFS > 0);
const _: () = assert!(MAX_PROOF_OBLIGATIONS > 0);
const _: () = assert!(MAX_PROOF_LAYERS > 0);
const _: () = assert!(MAX_LAYER_DIRECT_DIAGNOSTICS_PER_LAYER > 0);
const _: () = assert!(MAX_LAYER_LINK_DIAGNOSTICS_PER_CHILD > 0);
const _: () = assert!(MAX_DENY_DIRECT_DIAGNOSTICS_PER_CASE > 0);
const _: () = assert!(MAX_EVIDENCE_FIXED_DIAGNOSTICS_PER_ITEM > 0);
const _: () = assert!(MAX_EXEMPTION_DIAGNOSTICS > 0);
const _: () = assert!(MAX_STATUS_DIAGNOSTICS > 0);
const _: () = assert!(MAX_AGGREGATE_DIAGNOSTICS_PER_OBLIGATION > 0);
const _: () = assert!(MAX_TRACEABILITY_ENTRY_DIAGNOSTICS >= MAX_COVERAGE_ITEMS);

/// A diagnostics list bounded by one maximum and label.
pub(super) type Sink<'a> = molten_preserves_core::bounded::DiagnosticSink<'a, Vec<String>, usize>;

/// Deny-path classes a complete deny-path matrix covers.
pub const REQUIRED_DENY_CLASSES: &[&str] = &[
    "missing-artifact",
    "stale-ref",
    "malformed-schema",
    "wrong-signer",
    "wrong-purpose",
    "tampered-bytes",
    "duplicate-receipt",
    "denied-mutation",
    "diagnostic-only-not-pass",
];

pub(super) fn ensure_count_at_most(count: usize, maximum: usize, label: &str) -> Result<()> {
    Ok(molten_preserves_core::bounded::ensure_count_at_most(count, maximum, label)?)
}

pub(super) fn checked_add_count(left: usize, right: usize, label: &str) -> Result<usize> {
    left.checked_add(right).ok_or_else(|| EvidenceError::invalid(format!("{label} count overflow")))
}

pub(super) fn checked_mul_count(left: usize, right: usize, label: &str) -> Result<usize> {
    left.checked_mul(right).ok_or_else(|| EvidenceError::invalid(format!("{label} count overflow")))
}

pub(super) fn validate_requirement(requirement: &RequirementInput) -> Result<()> {
    validate_requirement_id(&requirement.id)?;
    validate_text("requirement source", &requirement.source)?;
    validate_kind(&requirement.kind)
}

pub(super) fn validate_requirement_id(id: &str) -> Result<()> {
    validate_text("requirement id", id)?;
    if id.chars().any(char::is_whitespace) {
        return Err(EvidenceError::invalid(format!("traceability requirement id {id} must not contain whitespace")));
    }
    Ok(())
}

pub(super) fn validate_kind(kind: &str) -> Result<()> {
    match kind {
        "evidence" | "documentation" | "operator" | "other" => Ok(()),
        other => Err(EvidenceError::invalid(format!("unsupported traceability requirement kind {other}"))),
    }
}

pub(super) fn validate_coverage_kind(kind: &str) -> Result<()> {
    match kind {
        "positive" | "negative" => Ok(()),
        other => Err(EvidenceError::invalid(format!("coverage kind {other} must be positive or negative"))),
    }
}

/// The decision a run of `kind` coverage must reach: `pass` for positive, `deny` for negative.
pub(super) fn expected_decision(kind: &str) -> Result<&'static str> {
    match kind {
        "positive" => Ok("pass"),
        "negative" => Ok("deny"),
        other => Err(EvidenceError::invalid(format!("unsupported coverage kind {other}"))),
    }
}

pub(super) fn validate_decision(decision: &str) -> Result<()> {
    match decision {
        "pass" | "deny" => Ok(()),
        other => {
            Err(EvidenceError::invalid(format!("unsupported traceability decision {other}; expected pass or deny")))
        }
    }
}

pub(super) fn validate_text(label: &str, value: &str) -> Result<()> {
    if value.trim().is_empty() {
        Err(EvidenceError::invalid(format!("traceability {label} must not be empty")))
    } else {
        Ok(())
    }
}

pub(super) fn validate_ref(reference: &str, label: &str) -> Result<()> {
    crate::refs::validate_content_ref(reference)
        .map_err(|error| EvidenceError::invalid(format!("invalid {label} ref {reference}: {}", error.nested())))
}

/// The nested diagnostic of a non-canonical ref, or `None` for a canonical one.
pub(super) fn ref_issue(reference: &str) -> Option<String> {
    crate::refs::validate_content_ref(reference).err().map(|error| error.nested())
}

pub(super) fn validate_ref_list(label: &str, values: &[String], maximum: usize) -> Result<()> {
    ensure_count_at_most(values.len(), maximum, label)?;
    values.iter().try_for_each(|value| validate_ref(value, label))
}

pub(super) fn validate_string_list(label: &str, values: &[String], maximum: usize) -> Result<()> {
    ensure_count_at_most(values.len(), maximum, label)?;
    values.iter().try_for_each(|value| validate_text(label, value))
}

pub(super) fn validate_obligation_class(class: &str) -> Result<()> {
    obligation_expected_decision(class).map(|_| ())
}

/// The decision an obligation of `class` must reach.
pub(super) fn obligation_expected_decision(class: &str) -> Result<&'static str> {
    match class {
        "fail-closed-negative" => Ok("deny"),
        "input-validation" | "canonicalization" | "admission" | "mutation-boundary" | "replay-determinism" => {
            Ok("pass")
        }
        other => Err(EvidenceError::invalid(format!("unsupported proof obligation class {other}"))),
    }
}

pub(super) fn validate_layer_role(role: &str) -> Result<()> {
    match role {
        "pure-core" | "gate" | "replay" | "release" | "operator-readback" => Ok(()),
        other => Err(EvidenceError::invalid(format!("unsupported proof layer role {other}"))),
    }
}

pub(super) fn validate_deny_class(class: &str) -> Result<()> {
    if REQUIRED_DENY_CLASSES.contains(&class) {
        Ok(())
    } else {
        Err(EvidenceError::invalid(format!("unsupported deny-path class {class}")))
    }
}

pub(super) fn display_group(values: &[String]) -> String {
    if values.is_empty() {
        "none".to_owned()
    } else {
        values.join(", ")
    }
}
