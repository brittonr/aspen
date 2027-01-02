//! Kernel tests for the secret policy kernel. Every pinned ref and message was captured from the
//! `molten` root crate at commit `493563368`, before the extraction
//! (`src/parity_capture/secrets.rs` in the pre-extraction checkout).

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
mod decisions;
mod denials;
mod kinds;
mod masking;
mod ordering;
mod rehearsal;

use molten_preserves_core::model::*;

use super::*;

/// The fixed reference the parity capture derived from `label`.
fn r(label: &str) -> String {
    molten_preserves_core::build::content_ref_from_bytes(label.as_bytes())
}

fn hash(value: &PackedValue) -> String {
    molten_preserves_core::build::canonical_hash(value)
}

/// The first sensitive marker of a value whose sets and dictionaries hold at most one marker each,
/// where the packed byte order the kernel walk uses and the Preserves value order agree.
fn sole_marker(value: &PackedValue) -> impl FnOnce() -> crate::failure::Result<Option<String>> + '_ {
    move || {
        let found = molten_preserves_core::inspect::catalog::find_sensitive(value).expect("marker walk");
        Ok(found.map(|marker| marker.token))
    }
}

/// A marker port that must not be consulted: it fails every call.
fn unconsulted() -> crate::failure::Result<Option<String>> {
    Err(crate::failure::KernelError::invalid_harness("marker port consulted"))
}

fn label_input() -> ConfidentialLabelInput {
    ConfidentialLabelInput {
        surface: "trace".to_string(),
        field_path: "/events/*/payload".to_string(),
        classification: "credential".to_string(),
        schema_ref: r("label-schema"),
        policy_refs: vec![r("label-policy")],
    }
}

fn secret_input(expiry_ref: Option<String>) -> SecretRefInput {
    SecretRefInput {
        secret_id: "secret:parity".to_string(),
        scope_ref: r("scope"),
        allowed_uses: vec!["debug".to_string(), "export".to_string()],
        commitment_ref: r("commitment"),
        encryption_ref: r("encryption"),
        redaction_label_ref: r("redaction-label"),
        expiry_ref,
        revocation_refs: vec![r("revocation")],
        evidence_refs: vec![r("evidence")],
    }
}

fn encrypted_input() -> EncryptedRefInput {
    EncryptedRefInput {
        ciphertext_ref: r("ciphertext"),
        commitment_ref: r("commitment"),
        encryption_ref: r("encryption"),
        schema_ref: r("schema"),
        policy_refs: vec![r("policy")],
        evidence_refs: vec![r("evidence")],
    }
}

fn marker_input() -> RedactionMarkerInput {
    RedactionMarkerInput {
        reason: "private".to_string(),
        commitment_ref: r("commitment"),
        schema_ref: r("schema"),
        path_ref: r("path"),
        policy_refs: vec![r("policy")],
        receipt_ref: r("receipt"),
    }
}

fn transform_input(is_gate_preserving: bool, diagnostics: Vec<String>) -> RedactionTransformInput {
    RedactionTransformInput {
        source_ref: r("source"),
        output_ref: r("output"),
        policy_refs: vec![r("policy")],
        profile_ref: r("profile"),
        marker_refs: vec![r("marker")],
        is_gate_preserving,
        diagnostics,
    }
}

#[octet::sealed_enum]
#[derive(Clone, Copy)]
enum RevealAuthorityState {
    Authorized,
    Unauthorized,
    Revoked,
}

fn reveal_input(encrypted_ref: Option<String>, authority: RevealAuthorityState) -> RevealReceiptInput {
    let authority_refs = match authority {
        RevealAuthorityState::Authorized | RevealAuthorityState::Revoked => vec![r("authority")],
        RevealAuthorityState::Unauthorized => Vec::new(),
    };
    let revocation_refs = match authority {
        RevealAuthorityState::Revoked => vec![r("revocation")],
        RevealAuthorityState::Authorized | RevealAuthorityState::Unauthorized => Vec::new(),
    };
    assert_eq!(authority_refs.is_empty(), matches!(authority, RevealAuthorityState::Unauthorized));
    assert_eq!(revocation_refs.is_empty(), !matches!(authority, RevealAuthorityState::Revoked));
    RevealReceiptInput {
        secret_ref: r("secret"),
        encrypted_ref,
        requester_ref: r("requester"),
        purpose: "replay".to_string(),
        plaintext_ref: Some(r("plaintext")),
        commitment_ref: r("commitment"),
        authority_refs,
        policy_refs: vec![r("policy")],
        resource_refs: vec![r("resource")],
        effect_handle_refs: vec![r("effect")],
        revocation_refs,
    }
}

fn decrypt_input(reveal: Option<String>, commitment: &str) -> DecryptReceiptInput {
    DecryptReceiptInput {
        encrypted_ref: r("encrypted"),
        requester_ref: r("requester"),
        purpose: "adapter-use".to_string(),
        plaintext_ref: Some(r("plaintext")),
        commitment_ref: r(commitment),
        expected_commitment_ref: r("commitment"),
        has_reveal_authority: reveal.is_some(),
        reveal_receipt_ref: reveal,
        authority_refs: vec![r("authority")],
        policy_refs: vec![r("policy")],
        resource_refs: vec![r("resource")],
        effect_handle_refs: vec![r("effect")],
    }
}

fn replay_input(actual: &str, is_plaintext_required: bool) -> CommitmentReplayInput {
    CommitmentReplayInput {
        expected_commitment_ref: r("commitment"),
        actual_commitment_ref: r(actual),
        reveal_receipt_ref: None,
        is_plaintext_required,
    }
}

fn bundle_input(is_gate_preserving: bool) -> PrivateBundleProfileInput {
    PrivateBundleProfileInput {
        profile_ref: r("bundle-profile"),
        encrypted_refs: vec![r("encrypted"), r("encrypted-2")],
        reveal_receipt_refs: vec![r("reveal")],
        transform_receipt_ref: r("transform"),
        is_gate_preserving,
    }
}
