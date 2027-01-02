//! The reviewed hardening vocabularies and the shared field validators.

use crate::denial::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

pub const DECISION_PASS: &str = "pass";
pub const DECISION_DENY: &str = "deny";
pub const EVIDENCE_ONLY_CAVEAT: &str = "receipt is evidence-only and does not grant authority, policy, provenance, resource, transport, source-gate, retention, destructive-operation, deployment, or release trust";
pub const DIAGNOSTIC_VIEW_CAVEAT: &str =
    "rendered text, JUnit, JSON, markdown, and terminal output are diagnostic views over canonical artifacts";
/// The match-everything nextest filter, which partitions nothing.
pub const NEXTEST_ALL_FILTER: &str = "all()";
const MAX_ITEMS: usize = 4096;
const MAX_REFS: usize = 256;

pub const ALLOWED_BOUNDARY_CLASSES: &[&str] = &[
    "envelope-send",
    "envelope-receive",
    "dataspace-assert",
    "dataspace-retract",
    "dataspace-observe",
    "policy-pass",
    "policy-denial",
    "capability-pass",
    "capability-denial",
    "effect-request",
    "effect-response",
    "hostcall-request",
    "hostcall-denial",
    "resource-pass",
    "resource-exhaustion",
    "replay-pass",
    "replay-divergence",
    "redaction-pass",
    "redaction-denial",
    "adapter-pass",
    "adapter-denial",
    "adapter-failure",
    "pass-evidence-gate",
    "diagnostic-only-rejection",
];

/// The mutations every tamper family must be exercised with.
pub const REQUIRED_TAMPER_MUTATIONS: &[&str] = &[
    "missing-required-field",
    "stale-content-ref",
    "wrong-artifact-kind",
    "malformed-content-ref",
    "duplicate-member",
    "tampered-embedded-receipt",
    "noncanonical-value",
    "diagnostic-only-as-pass",
    "missing-child-receipt",
    "unsupported-schema-version",
];

/// The semantic nextest profiles a profile matrix must cover.
pub const REQUIRED_SEMANTIC_PROFILES: &[&str] = &[
    "fast-core",
    "harness",
    "cli",
    "distributed-simulation",
    "vm-platform",
    "dogfood-soak",
];

/// The partitions a deterministic profile excludes.
pub const REQUIRED_DETERMINISTIC_EXCLUSIONS: &[&str] =
    &["live-only", "vm-only", "exploratory", "retry-only", "diagnostic-only"];

pub(super) fn ensure_bound(count: usize, label: &str) -> Result<()> {
    Ok(molten_preserves_core::bounded::ensure_count_at_most(count, MAX_ITEMS, label)?)
}

pub(super) fn ensure_ref_bound(count: usize, label: &str) -> Result<()> {
    Ok(molten_preserves_core::bounded::ensure_count_at_most(count, MAX_REFS, label)?)
}

pub(super) fn decision_for(diagnostics: &[String]) -> &'static str {
    if diagnostics.is_empty() {
        DECISION_PASS
    } else {
        DECISION_DENY
    }
}

pub(super) fn validate_text(label: molten_preserves_core::view::FieldLabel<'_>, value: &str) -> Result<()> {
    crate::refs::require_non_empty(value, label)
}

pub(super) fn validate_decision(decision: &str) -> Result<()> {
    match decision {
        DECISION_PASS | DECISION_DENY => Ok(()),
        other => Err(KernelError::invalid(format!("unsupported decision {other}"))),
    }
}

pub(super) fn validate_ref(reference: &str, label: molten_preserves_core::view::FieldLabel<'_>) -> Result<()> {
    crate::refs::validate_labeled_ref(reference, label)
}

pub(super) fn validate_ref_list(label: &str, refs: &[String]) -> Result<()> {
    ensure_ref_bound(refs.len(), label)?;
    refs.iter()
        .try_for_each(|reference| validate_ref(reference, molten_preserves_core::view::FieldLabel(label)))
}

/// A `stale-ref:{reference}:{failure}` diagnostic for a non-canonical ref.
pub(super) fn stale_ref_diagnostic(
    reference: &str,
    label: molten_preserves_core::view::FieldLabel<'_>,
) -> Option<String> {
    validate_ref(reference, label)
        .err()
        .map(|error| format!("stale-ref:{reference}:{}", error.nested()))
}

pub(super) fn validate_requirement_ids(ids: &[String]) -> Result<()> {
    ensure_bound(ids.len(), "requirement ids")?;
    ids.iter()
        .try_for_each(|id| validate_text(molten_preserves_core::view::FieldLabel("requirement id"), id))
}

/// An invented digest is not the identity of any real artifact: a sequential
/// placeholder (at least 128 leading zero bits, e.g. `blake3:000…0101`) or a
/// single repeated nibble (e.g. `blake3:aaaa…`). Malformed refs are reported
/// separately as stale refs.
// r[impl molten.testing.evidence_matrix_native_producers]
pub fn is_placeholder_ref(reference: &str) -> bool {
    const PLACEHOLDER_ZERO_PREFIX: &str = "00000000000000000000000000000000";
    let Some(hex) = reference.strip_prefix("blake3:") else {
        return false;
    };
    let Some(first) = hex.bytes().next() else {
        return false;
    };
    hex.starts_with(PLACEHOLDER_ZERO_PREFIX) || hex.bytes().all(|byte| byte == first)
}
