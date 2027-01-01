//! Admission rules for protocol names, identifiers, references, and bounds.
//!
//! Each rule refuses with the exact diagnostic the shell reported before the kernel existed.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
type ProtocolError = crate::denial::ProtocolError;
type Result<T, E = ProtocolError> = crate::denial::Result<T, E>;

/// Protocol manifests hold at most this many roles, labels, payloads, branches, or refs.
pub const MAX_PROTOCOL_ITEMS: usize = 1024;
/// Protocol scripts, local states, and session gates hold at most this many steps.
pub const MAX_PROTOCOL_STEPS: usize = 256;

const _: () = assert!(MAX_PROTOCOL_ITEMS > 0);
const _: () = assert!(MAX_PROTOCOL_STEPS > 0);

/// A protocol name: non-empty ASCII alphanumerics plus `:`, `-`, `_`, and `.`.
pub fn validate_name(value: &str, label: &str) -> Result<()> {
    let has_valid_chars = value
        .chars()
        .all(|ch| ch.is_ascii_alphanumeric() || ch == ':' || ch == '-' || ch == '_' || ch == '.');
    if !value.is_empty() && has_valid_chars {
        return Ok(());
    }
    Err(ProtocolError::artifact(format!("invalid {label}: {value}")))
}

pub fn validate_protocol_id(value: &str) -> Result<()> {
    if value.starts_with("proto:") {
        return Ok(());
    }
    Err(ProtocolError::artifact(format!("expected proto: protocol id, got {value}")))
}

pub fn validate_session_id(value: &str) -> Result<()> {
    if value.starts_with("session:") {
        return Ok(());
    }
    Err(ProtocolError::artifact(format!("expected session: protocol session id, got {value}")))
}

pub fn validate_direction(value: &str) -> Result<()> {
    if value == "send" || value == "recv" {
        return Ok(());
    }
    Err(ProtocolError::artifact(format!("unsupported protocol local action direction {value}")))
}

pub fn validate_gate_decision(value: &str, label: &str) -> Result<()> {
    if matches!(value, "pass" | "deny") {
        return Ok(());
    }
    Err(ProtocolError::artifact(format!("unsupported {label} {value}")))
}

/// Bounded, individually valid, pairwise distinct names.
pub fn validate_unique_names(values: &[String], label: &str) -> Result<()> {
    ensure_count_at_most(values.len(), MAX_PROTOCOL_ITEMS, label)?;
    for value in values {
        validate_name(value, label)?;
    }
    for (index, left) in values.iter().enumerate() {
        if values.iter().skip(index.saturating_add(1)).any(|right| left == right) {
            return Err(ProtocolError::artifact(format!("duplicate {label} entry {left}")));
        }
    }
    Ok(())
}

/// Pairwise distinct choice branch labels.
pub fn validate_unique_branch_labels(branches: &[crate::manifest::ProtocolBranchInput]) -> Result<()> {
    for (index, left) in branches.iter().enumerate() {
        if branches.iter().skip(index.saturating_add(1)).any(|right| left.label == right.label) {
            return Err(ProtocolError::artifact(format!("duplicate protocol branch label {}", left.label)));
        }
    }
    Ok(())
}

pub fn require_member(value: &str, values: &[String], label: &str) -> Result<()> {
    if values.iter().any(|item| item == value) {
        return Ok(());
    }
    Err(ProtocolError::artifact(format!("unknown {label}: {value}")))
}

/// A canonical `blake3:` content ref.
// r[impl molten.runtime_spine.canonical_content_refs.migration]
pub fn require_ref(reference: &str, label: &str) -> Result<()> {
    molten_preserves_core::identity::validate_ref(reference).map_err(|issue| {
        ProtocolError::artifact(format!(
            "expected canonical content ref for {label}, got {reference}: {}",
            ref_issue(reference, issue).rendered()
        ))
    })
}

/// A bounded list of canonical content refs.
pub fn validate_refs(refs: &[String], label: &str) -> Result<()> {
    ensure_count_at_most(refs.len(), MAX_PROTOCOL_ITEMS, label)?;
    for reference in refs {
        require_ref(reference, label)?;
    }
    Ok(())
}

/// The protocol count bound: at most `maximum` items, or a `{label} count .. exceeds bound ..`
/// denial.
pub(crate) fn ensure_count_at_most(actual: usize, maximum: usize, label: &str) -> Result<()> {
    if actual <= maximum {
        return Ok(());
    }
    Err(ProtocolError::artifact(format!("{label} count {actual} exceeds bound {maximum}")))
}

/// The refusal a content-ref check reports for `reference`, as the shell's reference rule
/// renders it.
pub fn ref_issue(reference: &str, issue: molten_preserves_core::identity::RefError) -> ProtocolError {
    ProtocolError::artifact(format!("{issue}, got {reference}"))
}
