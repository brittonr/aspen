//! The records of the confidentiality fixture, each built and parsed back.

use crate::failure::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
use crate::vault::rules::*;
use crate::vault::*;

/// The fixed evidence refs every fixture record cites.
pub(super) struct FixtureRefs {
    pub(super) policy: Vec<String>,
    pub(super) evidence: Vec<String>,
    pub(super) authority: Vec<String>,
    pub(super) resource: Vec<String>,
    pub(super) effect: Vec<String>,
    pub(super) commitment: String,
    pub(super) encryption: String,
}

pub(super) fn fixture_refs() -> FixtureRefs {
    FixtureRefs {
        policy: vec![fixture_ref("secret-policy")],
        evidence: vec![fixture_ref("secret-evidence")],
        authority: vec![fixture_ref("secret-authority")],
        resource: vec![fixture_ref("secret-resource")],
        effect: vec![fixture_ref("secret-effect-handle")],
        commitment: fixture_ref("secret-commitment"),
        encryption: fixture_ref("secret-encryption-profile"),
    }
}

pub(super) fn fixture_secret(labels: &[ConfidentialLabel], refs: &FixtureRefs) -> Result<SecretRef> {
    let primary_label =
        labels.first().ok_or_else(|| KernelError::invalid_harness("secrets fixture missing field label"))?;
    let uses = ["debug", "replay", "export", "adapter-use"];
    let value = secret_ref_value(&SecretRefInput {
        secret_id: "secret:fixture".to_string(),
        scope_ref: fixture_ref("scope-service"),
        allowed_uses: uses.map(str::to_string).to_vec(),
        commitment_ref: refs.commitment.clone(),
        encryption_ref: refs.encryption.clone(),
        redaction_label_ref: primary_label.label_ref.clone(),
        expiry_ref: None,
        revocation_refs: Vec::new(),
        evidence_refs: refs.evidence.clone(),
    })?;
    parse_secret_ref(&value)
}

pub(super) fn fixture_encrypted(refs: &FixtureRefs) -> Result<EncryptedRef> {
    let value = encrypted_ref_value(&EncryptedRefInput {
        ciphertext_ref: fixture_ref("ciphertext"),
        commitment_ref: refs.commitment.clone(),
        encryption_ref: refs.encryption.clone(),
        schema_ref: fixture_ref("secret-schema"),
        policy_refs: refs.policy.clone(),
        evidence_refs: refs.evidence.clone(),
    })?;
    parse_encrypted_ref(&value)
}

pub(super) fn fixture_redaction() -> Result<(RedactionMarker, RedactionTransformReceipt)> {
    let label = "credential";
    let sensitive_value =
        molten_preserves_core::build::record(label, vec![molten_preserves_core::build::string("do-not-render")]);
    // The value's own label is its first sensitive marker in any child order.
    let redacted = redacted_view(&sensitive_value, None, || Ok::<_, KernelError>(Some(label.to_string())))?;
    let marker = redacted
        .marker
        .ok_or_else(|| KernelError::invalid_harness("secrets fixture expected redaction marker"))?;
    let transform = redacted
        .transform_receipt
        .ok_or_else(|| KernelError::invalid_harness("secrets fixture expected transform receipt"))?;
    Ok((marker, transform))
}

fn reveal(
    secret: &SecretRef,
    encrypted: &EncryptedRef,
    refs: &FixtureRefs,
    authority: &[String],
) -> Result<RevealReceipt> {
    let value = reveal_receipt_value(&RevealReceiptInput {
        secret_ref: secret.secret_ref.clone(),
        encrypted_ref: Some(encrypted.encrypted_ref.clone()),
        requester_ref: fixture_ref("requester"),
        purpose: "debug".to_string(),
        plaintext_ref: Some(fixture_ref("plaintext")),
        commitment_ref: refs.commitment.clone(),
        authority_refs: authority.to_vec(),
        policy_refs: refs.policy.clone(),
        resource_refs: refs.resource.clone(),
        effect_handle_refs: refs.effect.clone(),
        revocation_refs: Vec::new(),
    })?;
    parse_reveal_receipt(&value)
}

/// The reveal denied for missing authority, then the one admitted with it.
pub(super) fn fixture_reveals(
    secret: &SecretRef,
    encrypted: &EncryptedRef,
    refs: &FixtureRefs,
) -> Result<(RevealReceipt, RevealReceipt)> {
    Ok((reveal(secret, encrypted, refs, &[])?, reveal(secret, encrypted, refs, &refs.authority)?))
}

fn decrypt_input(encrypted: &EncryptedRef, refs: &FixtureRefs) -> DecryptReceiptInput {
    DecryptReceiptInput {
        encrypted_ref: encrypted.encrypted_ref.clone(),
        requester_ref: fixture_ref("requester"),
        purpose: "adapter-use".to_string(),
        plaintext_ref: Some(fixture_ref("plaintext")),
        commitment_ref: refs.commitment.clone(),
        expected_commitment_ref: refs.commitment.clone(),
        reveal_receipt_ref: None,
        has_reveal_authority: false,
        authority_refs: refs.authority.clone(),
        policy_refs: refs.policy.clone(),
        resource_refs: refs.resource.clone(),
        effect_handle_refs: refs.effect.clone(),
    }
}

/// The decrypt denied without a reveal receipt, then the one bound to `reveal_pass`.
pub(super) fn fixture_decrypts(
    encrypted: &EncryptedRef,
    refs: &FixtureRefs,
    reveal_pass: &RevealReceipt,
) -> Result<(DecryptReceipt, DecryptReceipt)> {
    let denied = decrypt_receipt_value(&decrypt_input(encrypted, refs))?;
    let passed = decrypt_receipt_value(&DecryptReceiptInput {
        plaintext_ref: reveal_pass.plaintext_ref.clone(),
        expected_commitment_ref: encrypted.commitment_ref.clone(),
        reveal_receipt_ref: Some(reveal_pass.receipt_ref.clone()),
        has_reveal_authority: reveal_pass.decision == "pass",
        ..decrypt_input(encrypted, refs)
    })?;
    Ok((parse_decrypt_receipt(&denied)?, parse_decrypt_receipt(&passed)?))
}

pub(super) fn fixture_replay(encrypted: &EncryptedRef, refs: &FixtureRefs) -> Result<CommitmentReplayReceipt> {
    let value = commitment_replay_receipt_value(&CommitmentReplayInput {
        expected_commitment_ref: refs.commitment.clone(),
        actual_commitment_ref: encrypted.commitment_ref.clone(),
        reveal_receipt_ref: None,
        is_plaintext_required: false,
    })?;
    parse_commitment_replay_receipt(&value)
}
