//! Native Aspen commitment and reveal-receipt metadata for the Vault Authority.
//!
//! Bridges `molten-vault-core` envelope commitments to Aspen's `blake3:` content-ref and
//! confidential-label vocabulary (`molten_catalog_upgrades_core::vault`). Plaintext bytes never
//! appear in any ref or receipt.

/// Confidential classification label matching Aspen's `molten_catalog_upgrades_core::vault`
/// vocabulary.
pub const CONFIDENTIAL_LABEL_SECRET: &str = "secret";
/// Schema identifier for Aspen native vault encrypted references.
pub const VAULT_ENCRYPTED_REF_SCHEMA: &str = "molten/vault-encrypted-ref/v1";
/// Schema identifier for Aspen native vault reveal receipts.
pub const VAULT_REVEAL_RECEIPT_SCHEMA: &str = "molten/vault-reveal-receipt/v1";

const SECRET_ID_REF_DOMAIN: &[u8] = b"aspen.vault.secret-identity-ref.v1\0";
const REVEAL_RECEIPT_DOMAIN: &[u8] = b"aspen.vault.reveal-receipt.v1\0";

/// Deterministic `blake3:<64-hex>` content reference for a [`crate::identity::SecretId`].
#[must_use]
pub fn secret_identity_ref(id: &crate::identity::SecretId) -> alloc::string::String {
    let mut hasher = blake3::Hasher::new();
    hasher.update(SECRET_ID_REF_DOMAIN);
    hasher.update(id.canonical_string().as_bytes());
    alloc::format!("blake3:{}", hasher.finalize().to_hex())
}

/// Aspen-compatible encrypted reference metadata for a sealed envelope.
///
/// Possessing a [`SealedSecretRef`] is never authority to decrypt the referenced ciphertext.
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
#[derive(serde::Serialize)]
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SealedSecretRef {
    pub schema: alloc::string::String,
    pub secret_ref: alloc::string::String,
    pub ciphertext_ref: alloc::string::String,
    pub commitment_ref: alloc::string::String,
    pub encryption_ref: alloc::string::String,
    pub confidential_label: alloc::string::String,
    pub version: u64,
}

/// Decision recorded in a [`RevealReceipt`].
#[derive(Clone)]
#[derive(Copy)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
#[derive(serde::Serialize)]
#[derive(serde::Deserialize)]
#[serde(rename_all = "snake_case")]
#[octet::sealed_enum]
pub enum RevealDecision {
    Pass,
    Deny,
}

impl RevealDecision {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Pass => "pass",
            Self::Deny => "deny",
        }
    }
}

/// Parameters for [`build_reveal_receipt`].
pub struct RevealReceiptInput<'a> {
    pub decision: RevealDecision,
    pub secret_id: &'a crate::identity::SecretId,
    pub envelope: Option<&'a crate::policy::EnvelopeCiphertext>,
    pub requester_machine: &'a str,
    pub requester_unit: &'a str,
    pub capability_claim_ref: Option<alloc::string::String>,
    pub reason: Option<alloc::string::String>,
    pub timestamp_ms: u64,
}

/// Typed reveal decision receipt carrying BLAKE3 commitment metadata and zero plaintext.
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
#[derive(serde::Serialize)]
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RevealReceipt {
    pub schema: alloc::string::String,
    pub receipt_ref: alloc::string::String,
    pub decision: RevealDecision,
    pub secret_id: crate::identity::SecretId,
    pub secret_ref: alloc::string::String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub encrypted_ref: Option<SealedSecretRef>,
    pub requester_machine: alloc::string::String,
    pub requester_unit: alloc::string::String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<u64>,
    pub commitment_ref: alloc::string::String,
    pub confidential_label: alloc::string::String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub capability_claim_ref: Option<alloc::string::String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<alloc::string::String>,
    pub timestamp_ms: u64,
}

/// Construct an Aspen-compatible [`SealedSecretRef`] from a secret identifier and its sealed
/// envelope.
#[must_use]
pub fn build_encrypted_ref(
    id: &crate::identity::SecretId,
    envelope: &crate::policy::EnvelopeCiphertext,
) -> SealedSecretRef {
    SealedSecretRef {
        schema: alloc::string::String::from(VAULT_ENCRYPTED_REF_SCHEMA),
        secret_ref: secret_identity_ref(id),
        ciphertext_ref: alloc::format!("blake3:{}", envelope.ciphertext_blake3),
        commitment_ref: alloc::format!("blake3:{}", envelope.aad_blake3),
        encryption_ref: alloc::string::String::from(crate::crypto::ENVELOPE_ALGORITHM),
        confidential_label: alloc::string::String::from(CONFIDENTIAL_LABEL_SECRET),
        version: envelope.version,
    }
}

/// Construct a deterministic, content-addressed [`RevealReceipt`] for an allowed or denied
/// vault fetch. Denied receipts never attach a [`SealedSecretRef`].
#[must_use]
pub fn build_reveal_receipt(input: &RevealReceiptInput<'_>) -> RevealReceipt {
    let secret_ref = secret_identity_ref(input.secret_id);
    let (encrypted_ref, version, commitment_ref) = match (input.decision, input.envelope) {
        (RevealDecision::Pass, Some(env)) => {
            let eref = build_encrypted_ref(input.secret_id, env);
            let comm = eref.ciphertext_ref.clone();
            (Some(eref), Some(env.version), comm)
        }
        _ => (None, None, secret_ref.clone()),
    };

    let mut hasher = blake3::Hasher::new();
    hasher.update(REVEAL_RECEIPT_DOMAIN);
    hasher.update(input.decision.as_str().as_bytes());
    hasher.update(b"\0");
    hasher.update(secret_ref.as_bytes());
    hasher.update(b"\0");
    hasher.update(commitment_ref.as_bytes());
    hasher.update(b"\0");
    hasher.update(input.requester_machine.as_bytes());
    hasher.update(b"\0");
    hasher.update(input.requester_unit.as_bytes());
    hasher.update(b"\0");
    hasher.update(&version.unwrap_or(0).to_be_bytes());
    hasher.update(&input.timestamp_ms.to_be_bytes());
    if let Some(claim_ref) = input.capability_claim_ref.as_deref() {
        hasher.update(b"\0cap:");
        hasher.update(claim_ref.as_bytes());
    }
    if let Some(deny_reason) = input.reason.as_deref() {
        hasher.update(b"\0reason:");
        hasher.update(deny_reason.as_bytes());
    }
    let receipt_ref = alloc::format!("blake3:{}", hasher.finalize().to_hex());
    debug_assert!(!receipt_ref.is_empty());
    debug_assert!(input.decision == RevealDecision::Pass || encrypted_ref.is_none());

    RevealReceipt {
        schema: alloc::string::String::from(VAULT_REVEAL_RECEIPT_SCHEMA),
        receipt_ref,
        decision: input.decision,
        secret_id: input.secret_id.clone(),
        secret_ref,
        encrypted_ref,
        requester_machine: alloc::string::String::from(input.requester_machine),
        requester_unit: alloc::string::String::from(input.requester_unit),
        version,
        commitment_ref,
        confidential_label: alloc::string::String::from(CONFIDENTIAL_LABEL_SECRET),
        capability_claim_ref: input.capability_claim_ref.clone(),
        reason: input.reason.clone(),
        timestamp_ms: input.timestamp_ms,
    }
}
