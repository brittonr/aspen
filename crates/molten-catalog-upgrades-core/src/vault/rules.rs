//! Input validation and the evidence gate shared by the secret receipt builders.

use molten_preserves_core::bounded::VecSink;
use molten_preserves_core::model::*;

use crate::failure::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
use crate::vault::lexicon::*;

/// The evidence a reveal or decrypt request carries.
pub(super) struct GateEvidence<'a> {
    pub(super) authority_refs: &'a [String],
    pub(super) policy_refs: &'a [String],
    pub(super) resource_refs: &'a [String],
    pub(super) effect_handle_refs: &'a [String],
    pub(super) revocation_refs: &'a [String],
    pub(super) operation: &'a str,
}

/// Appends one diagnostic per missing kind of evidence, and one when the secret is revoked.
pub(super) fn collect_gate_diagnostics(input: GateEvidence<'_>, diagnostics: &mut impl VecSink<String>) -> Result<()> {
    let operation = input.operation;
    let missing = [
        (input.authority_refs.is_empty(), "authority"),
        (input.policy_refs.is_empty(), "policy"),
        (input.resource_refs.is_empty(), "resource"),
        (input.effect_handle_refs.is_empty(), "effect-handle"),
    ];
    for (_, kind) in missing.iter().filter(|(is_missing, _)| *is_missing) {
        push_diagnostic(diagnostics, format!("{operation} requires {kind} evidence"), "secrets diagnostics")?;
    }
    if !input.revocation_refs.is_empty() {
        let diagnostic = format!("{operation} denied because secret has revocation refs");
        push_diagnostic(diagnostics, diagnostic, "secrets diagnostics")?;
    }
    Ok(())
}

pub(super) fn push_diagnostic(diagnostics: &mut impl VecSink<String>, diagnostic: String, label: &str) -> Result<()> {
    Ok(molten_preserves_core::bounded::push(diagnostics, diagnostic, MAX_SECRET_DIAGNOSTICS, label)?)
}

/// `pass` without diagnostics, `deny` otherwise.
pub(super) fn decision_of(diagnostics: &[String]) -> &'static str {
    if diagnostics.is_empty() { "pass" } else { "deny" }
}

pub(super) fn diagnostics_value(diagnostics: &[String]) -> PackedValue {
    molten_preserves_core::build::record("diagnostics", vec![molten_preserves_core::build::refs_sequence(diagnostics)])
}

/// The canonical reference of a fixed label, as the secrets fixtures derive their refs.
pub(super) fn fixture_ref(label: &str) -> String {
    molten_preserves_core::build::content_ref_from_bytes(label.as_bytes())
}

const CONFIDENTIAL_KINDS: &[&str] = &["secret", "credential", "private", "policy", "encrypted-ref"];
const SECRET_PURPOSES: &[&str] = &["debug", "replay", "export", "adapter-use"];

/// Closed vocabularies validated by the secret-policy kernel.
#[derive(Clone, Copy)]
pub(super) enum Vocabulary {
    Classification,
    RedactionReason,
    Purpose,
}

impl Vocabulary {
    pub(super) fn validate(self, value: &str) -> Result<()> {
        let (admitted, subject) = match self {
            Self::Classification => (CONFIDENTIAL_KINDS, "confidential classification"),
            Self::RedactionReason => (CONFIDENTIAL_KINDS, "redaction reason"),
            Self::Purpose => (SECRET_PURPOSES, "secret purpose"),
        };
        if admitted.contains(&value) {
            return Ok(());
        }
        Err(KernelError::invalid_harness(format!("unsupported {subject} {value}")))
    }
}

pub(super) fn validate_allowed_uses(values: &[String]) -> Result<()> {
    molten_preserves_core::bounded::ensure_count_at_most(values.len(), MAX_SECRET_USES, "secret allowed uses")?;
    values.iter().try_for_each(|value| Vocabulary::Purpose.validate(value))
}

pub(super) fn validate_non_empty(value: &str, label: &str) -> Result<()> {
    if value.is_empty() {
        Err(KernelError::invalid_harness(format!("{label} must not be empty")))
    } else {
        Ok(())
    }
}

/// `{label} must be a canonical content ref: ...`, the shell's message for a malformed reference.
// r[impl molten.runtime_spine.canonical_content_refs.migration]
pub(super) fn validate_ref(value: &str, label: &str) -> Result<()> {
    molten_preserves_core::identity::validate_ref(value).map_err(|error| {
        KernelError::View(molten_preserves_core::view::ViewError::ContentRef {
            field: label.to_string(),
            value: value.to_string(),
            error,
        })
    })
}

pub(super) fn validate_optional_ref(value: Option<&str>, label: &str) -> Result<()> {
    value.map_or(Ok(()), |value| validate_ref(value, label))
}

pub(super) fn validate_refs(values: &[String], label: &str) -> Result<()> {
    molten_preserves_core::bounded::ensure_count_at_most(values.len(), MAX_SECRET_REFS, label)?;
    values.iter().try_for_each(|value| validate_ref(value, label))
}

pub(super) fn validate_diagnostics(values: &[String], label: &str) -> Result<()> {
    Ok(molten_preserves_core::bounded::ensure_count_at_most(values.len(), MAX_SECRET_DIAGNOSTICS, label)?)
}

/// A decision core's outcome: `pass` exactly when there are no diagnostics.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SecretStateDecision {
    pub decision: String,
    pub diagnostics: Vec<String>,
    pub plaintext_authorized: bool,
    pub gate_preserving: bool,
    pub cleanup_authorized: bool,
}

/// `pass` exactly when there are no diagnostics; each requested grant holds only on `pass`.
pub(super) fn settle(
    diagnostics: Vec<String>,
    is_plaintext_requested: bool,
    is_gate_preserving: bool,
    is_cleanup_requested: bool,
) -> SecretStateDecision {
    let is_pass = diagnostics.is_empty();
    SecretStateDecision {
        decision: if is_pass { "pass" } else { "deny" }.to_string(),
        diagnostics,
        plaintext_authorized: is_pass && is_plaintext_requested,
        gate_preserving: is_pass && is_gate_preserving,
        cleanup_authorized: is_pass && is_cleanup_requested,
    }
}
