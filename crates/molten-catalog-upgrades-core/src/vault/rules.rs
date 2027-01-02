//! Input validation and the evidence gate shared by the secret receipt builders.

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

/// Returns one diagnostic per missing kind of evidence, and one when the secret is revoked.
pub(super) fn gate_diagnostics(input: GateEvidence<'_>) -> Result<Vec<String>> {
    let operation = input.operation;
    let missing = [
        (input.authority_refs.is_empty(), "authority"),
        (input.policy_refs.is_empty(), "policy"),
        (input.resource_refs.is_empty(), "resource"),
        (input.effect_handle_refs.is_empty(), "effect-handle"),
    ];
    let mut diagnostics: Vec<String> = missing
        .iter()
        .filter(|(is_missing, _)| *is_missing)
        .map(|(_, kind)| format!("{operation} requires {kind} evidence"))
        .collect();
    if !input.revocation_refs.is_empty() {
        diagnostics.push(format!("{operation} denied because secret has revocation refs"));
    }
    validate_diagnostics(&diagnostics, "secrets diagnostics")?;
    Ok(diagnostics)
}

pub(super) fn bounded_diagnostics(diagnostics: Vec<String>, label: &str) -> Result<Vec<String>> {
    validate_diagnostics(&diagnostics, label)?;
    Ok(diagnostics)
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
#[octet::sealed_enum]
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

pub(super) fn validate_non_empty(value: &str, label: molten_preserves_core::view::FieldLabel<'_>) -> Result<()> {
    if value.is_empty() {
        Err(KernelError::invalid_harness(format!("{} must not be empty", label.as_str())))
    } else {
        Ok(())
    }
}

/// `{label} must be a canonical content ref: ...`, the shell's message for a malformed reference.
// r[impl molten.runtime_spine.canonical_content_refs.migration]
pub(super) fn validate_ref(value: &str, label: molten_preserves_core::view::FieldLabel<'_>) -> Result<()> {
    molten_preserves_core::identity::validate_ref(value).map_err(|error| {
        KernelError::View(molten_preserves_core::view::ViewError::ContentRef {
            field: label.as_str().to_string(),
            value: value.to_string(),
            error,
        })
    })
}

pub(super) fn validate_optional_ref(value: Option<&str>, label: &str) -> Result<()> {
    value.map_or(Ok(()), |value| validate_ref(value, molten_preserves_core::view::FieldLabel(label)))
}

pub(super) fn validate_refs(values: &[String], label: &str) -> Result<()> {
    molten_preserves_core::bounded::ensure_count_at_most(values.len(), MAX_SECRET_REFS, label)?;
    let field_label = molten_preserves_core::view::FieldLabel(label);
    values.iter().try_for_each(|value| validate_ref(value, field_label))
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

/// Grants requested when settling a secret-state decision.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct SettlementGrants {
    pub is_plaintext_requested: bool,
    pub is_gate_preserving: bool,
    pub is_cleanup_requested: bool,
}

/// `pass` exactly when there are no diagnostics; each requested grant holds only on `pass`.
pub(super) fn settle(diagnostics: Vec<String>, grants: SettlementGrants) -> SecretStateDecision {
    let is_pass = diagnostics.is_empty();
    SecretStateDecision {
        decision: if is_pass { "pass" } else { "deny" }.to_string(),
        diagnostics,
        plaintext_authorized: is_pass && grants.is_plaintext_requested,
        gate_preserving: is_pass && grants.is_gate_preserving,
        cleanup_authorized: is_pass && grants.is_cleanup_requested,
    }
}
