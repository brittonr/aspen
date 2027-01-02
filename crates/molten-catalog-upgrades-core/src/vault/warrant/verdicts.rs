//! Decision cores: whether a reveal and decrypt bind exactly to one secret, and whether a
//! redaction transform preserves the evidence a gate needs.

use crate::failure::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
use crate::vault::rules::*;
use crate::vault::*;

const ACCESS_LABEL: &str = "secret access diagnostics";
const REDACTION_LABEL: &str = "secret redaction diagnostics";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SecretAccessBindingInput<'a> {
    pub secret: &'a SecretRef,
    pub encrypted: &'a EncryptedRef,
    pub reveal: Option<&'a RevealReceipt>,
    pub decrypt: Option<&'a DecryptReceipt>,
    pub expected_plaintext_ref: Option<&'a str>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SecretRedactionGateInput<'a> {
    pub transform: &'a RedactionTransformReceipt,
    pub private_bundle: Option<&'a PrivateBundleProfile>,
    pub required_source_ref: &'a str,
    pub required_output_ref: &'a str,
    pub requires_gate_preserving: bool,
}

// r[impl molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
pub fn evaluate_secret_access_binding(input: SecretAccessBindingInput<'_>) -> Result<SecretStateDecision> {
    if let Some(expected_plaintext_ref) = input.expected_plaintext_ref {
        validate_ref(
            expected_plaintext_ref,
            molten_preserves_core::view::FieldLabel("secret access expected plaintext ref"),
        )?;
    }
    let Some(reveal) = input.reveal else {
        let diagnostics = bounded_diagnostics(vec![SECRET_ACCESS_REVEAL_MISSING.to_string()], ACCESS_LABEL)?;
        return Ok(settle(diagnostics, SettlementGrants::default()));
    };
    let mut diagnostics = reveal_binding_diagnostics(input, reveal);
    if let Some(decrypt) = input.decrypt {
        diagnostics.extend(decrypt_binding_diagnostics(input, reveal, decrypt));
    }
    if let Some(expected_plaintext_ref) = input.expected_plaintext_ref {
        let decrypt_plaintext = input.decrypt.and_then(|decrypt| decrypt.plaintext_ref.as_deref());
        let is_decrypt_plaintext_mismatch = decrypt_plaintext.is_some_and(|actual| actual != expected_plaintext_ref);
        let is_mismatch =
            reveal.plaintext_ref.as_deref() != Some(expected_plaintext_ref) || is_decrypt_plaintext_mismatch;
        if is_mismatch {
            diagnostics.push(SECRET_ACCESS_PLAINTEXT_MISMATCH.to_string());
        }
    }
    let diagnostics = bounded_diagnostics(diagnostics, ACCESS_LABEL)?;
    debug_assert!(!reveal.receipt_ref.is_empty());
    debug_assert!(u64::try_from(diagnostics.len()).is_ok_and(|count| count <= MAX_SECRET_DIAGNOSTICS));
    Ok(settle(diagnostics, SettlementGrants {
        is_plaintext_requested: true,
        ..SettlementGrants::default()
    }))
}

fn reveal_binding_diagnostics(input: SecretAccessBindingInput<'_>, reveal: &RevealReceipt) -> Vec<String> {
    let encrypted_ref = Some(input.encrypted.encrypted_ref.as_str());
    let is_commitment_mismatch =
        reveal.commitment_ref != input.secret.commitment_ref || reveal.commitment_ref != input.encrypted.commitment_ref;
    let checks = [
        (reveal.decision != "pass", SECRET_ACCESS_REVEAL_FAILED),
        (reveal.secret_ref != input.secret.secret_ref, SECRET_ACCESS_REVEAL_SECRET_MISMATCH),
        (reveal.encrypted_ref.as_deref() != encrypted_ref, SECRET_ACCESS_REVEAL_ENCRYPTED_MISMATCH),
        (is_commitment_mismatch, SECRET_ACCESS_REVEAL_COMMITMENT_MISMATCH),
    ];
    checks
        .into_iter()
        .filter(|(is_violated, _)| *is_violated)
        .map(|(_, diagnostic)| diagnostic.to_string())
        .collect()
}

fn decrypt_binding_diagnostics(
    input: SecretAccessBindingInput<'_>,
    reveal: &RevealReceipt,
    decrypt: &DecryptReceipt,
) -> Vec<String> {
    let is_commitment_mismatch = decrypt.commitment_ref != input.encrypted.commitment_ref
        || decrypt.commitment_ref != input.secret.commitment_ref;
    let checks = [
        (decrypt.decision != "pass", SECRET_ACCESS_DECRYPT_FAILED),
        (decrypt.encrypted_ref != input.encrypted.encrypted_ref, SECRET_ACCESS_DECRYPT_ENCRYPTED_MISMATCH),
        (
            decrypt.reveal_receipt_ref.as_deref() != Some(reveal.receipt_ref.as_str()),
            SECRET_ACCESS_DECRYPT_REVEAL_MISMATCH,
        ),
        (is_commitment_mismatch, SECRET_ACCESS_DECRYPT_COMMITMENT_MISMATCH),
        (decrypt.plaintext_ref != reveal.plaintext_ref, SECRET_ACCESS_PLAINTEXT_MISMATCH),
    ];
    checks
        .into_iter()
        .filter(|(is_violated, _)| *is_violated)
        .map(|(_, diagnostic)| diagnostic.to_string())
        .collect()
}

pub fn evaluate_secret_redaction_gate(input: SecretRedactionGateInput<'_>) -> Result<SecretStateDecision> {
    validate_ref(
        input.required_source_ref,
        molten_preserves_core::view::FieldLabel("secret redaction required source ref"),
    )?;
    validate_ref(
        input.required_output_ref,
        molten_preserves_core::view::FieldLabel("secret redaction required output ref"),
    )?;
    let mut diagnostics = Vec::new();
    let transform = input.transform;
    let is_transform_mismatch = transform.decision != "pass"
        || transform.source_ref != input.required_source_ref
        || transform.output_ref != input.required_output_ref;
    if is_transform_mismatch {
        diagnostics.push(SECRET_REDACTION_PROFILE_TRANSFORM_MISMATCH.to_string());
    }
    let is_bundle_gate_preserving = input
        .private_bundle
        .is_none_or(|profile| profile.is_gate_preserving && profile.transform_receipt_ref == transform.receipt_ref);
    let is_gate_preserving = transform.is_gate_preserving && is_bundle_gate_preserving;
    if input.requires_gate_preserving && !is_gate_preserving {
        diagnostics.push(SECRET_REDACTION_PROFILE_DIAGNOSTIC_ONLY.to_string());
    }
    let diagnostics = bounded_diagnostics(diagnostics, REDACTION_LABEL)?;
    debug_assert!(!is_transform_mismatch || !diagnostics.is_empty());
    debug_assert!(!input.requires_gate_preserving || is_gate_preserving || !diagnostics.is_empty());
    Ok(settle(diagnostics, SettlementGrants {
        is_gate_preserving,
        ..SettlementGrants::default()
    }))
}
