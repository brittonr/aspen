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

/// Maximum number of reveal receipts retained in [`crate::ledger::SecretCatalog`].
pub const MAX_REVEAL_RECEIPTS: u64 = crate::policy::MAX_AUDIT_EVENTS;

const SECRET_ID_REF_DOMAIN: &[u8] = b"aspen.vault.secret-identity-ref.v1\0";
const REVEAL_RECEIPT_DOMAIN: &[u8] = b"aspen.vault.reveal-receipt.v1\0";
const REVEAL_RECEIPT_SIG_KEY_CONTEXT: &str = "aspen.vault.reveal-receipt-signing-key.v1";
const REVEAL_RECEIPT_SIG_DOMAIN: &[u8] = b"aspen.vault.reveal-receipt-signature.v1\0";
const REVEAL_RECEIPT_KEY_ID_DOMAIN: &[u8] = b"aspen.vault.reveal-receipt-key-id.v1\0";

/// 32-byte zeroizing key used to authenticate [`VaultRevealReceipt`] records via BLAKE3 keyed MAC.
#[derive(Clone)]
#[derive(zeroize::Zeroize)]
#[derive(zeroize::ZeroizeOnDrop)]
pub struct RevealReceiptSigningKey([u8; 32]);

impl RevealReceiptSigningKey {
    /// Construct from 32 raw key bytes.
    #[must_use]
    pub const fn from_bytes(bytes: [u8; 32]) -> Self {
        Self(bytes)
    }

    /// Derive a domain-separated reveal-receipt signing key from the Cluster KEK.
    #[must_use]
    pub fn derive_from_kek(kek: &crate::policy::ClusterKek) -> Self {
        let derived = blake3::derive_key(REVEAL_RECEIPT_SIG_KEY_CONTEXT, kek.as_bytes());
        Self(derived)
    }

    /// Borrow the 32-byte MAC key material.
    #[must_use]
    pub const fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }

    /// Non-secret key fingerprint (`blake3:<16-hex>`) recorded in
    /// `VaultRevealReceipt::signer_key_id`.
    #[must_use]
    pub fn key_id(&self) -> alloc::string::String {
        let mut hasher = blake3::Hasher::new();
        hasher.update(REVEAL_RECEIPT_KEY_ID_DOMAIN);
        hasher.update(&self.0);
        let hex = hasher.finalize().to_hex();
        let short = hex.as_str().get(..16).unwrap_or(hex.as_str());
        alloc::format!("blake3:{short}")
    }
}

impl core::fmt::Debug for RevealReceiptSigningKey {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("RevealReceiptSigningKey([REDACTED])")
    }
}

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
/// Possessing a [`VaultEncryptedRef`] is never authority to decrypt the referenced ciphertext.
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
#[derive(serde::Serialize)]
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VaultEncryptedRef {
    pub schema: alloc::string::String,
    pub secret_ref: alloc::string::String,
    pub ciphertext_ref: alloc::string::String,
    pub commitment_ref: alloc::string::String,
    pub encryption_ref: alloc::string::String,
    pub confidential_label: alloc::string::String,
    pub version: u64,
}

/// Decision recorded in a [`VaultRevealReceipt`].
#[derive(Clone)]
#[derive(Copy)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
#[derive(serde::Serialize)]
#[derive(serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VaultRevealDecision {
    Pass,
    Deny,
}

impl VaultRevealDecision {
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
    pub decision: VaultRevealDecision,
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
pub struct VaultRevealReceipt {
    pub schema: alloc::string::String,
    pub receipt_ref: alloc::string::String,
    pub decision: VaultRevealDecision,
    pub secret_id: crate::identity::SecretId,
    pub secret_ref: alloc::string::String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub encrypted_ref: Option<VaultEncryptedRef>,
    pub requester_machine: alloc::string::String,
    pub requester_unit: alloc::string::String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<u64>,
    pub commitment_ref: alloc::string::String,
    pub confidential_label: alloc::string::String,
    #[serde(default)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub capability_claim_ref: Option<alloc::string::String>,
    #[serde(default)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lease_id: Option<alloc::string::String>,
    #[serde(default)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<alloc::string::String>,
    pub timestamp_ms: u64,
    #[serde(default)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub signer_key_id: Option<alloc::string::String>,
    #[serde(default)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub signature_blake3: Option<alloc::string::String>,
}

/// Construct an Aspen-compatible [`VaultEncryptedRef`] from a secret identifier and its sealed
/// envelope.
#[must_use]
pub fn build_encrypted_ref(
    id: &crate::identity::SecretId,
    envelope: &crate::policy::EnvelopeCiphertext,
) -> VaultEncryptedRef {
    VaultEncryptedRef {
        schema: alloc::string::String::from(VAULT_ENCRYPTED_REF_SCHEMA),
        secret_ref: secret_identity_ref(id),
        ciphertext_ref: alloc::format!("blake3:{}", envelope.ciphertext_blake3),
        commitment_ref: alloc::format!("blake3:{}", envelope.aad_blake3),
        encryption_ref: alloc::string::String::from(crate::crypto::ENVELOPE_ALGORITHM),
        confidential_label: alloc::string::String::from(CONFIDENTIAL_LABEL_SECRET),
        version: envelope.version,
    }
}

/// Construct a deterministic, content-addressed [`VaultRevealReceipt`] for an allowed or denied
/// vault fetch. Denied receipts never attach a [`VaultEncryptedRef`].
#[must_use]
pub fn build_reveal_receipt(input: &RevealReceiptInput<'_>) -> VaultRevealReceipt {
    let secret_ref = secret_identity_ref(input.secret_id);
    let (encrypted_ref, version, commitment_ref) = match (input.decision, input.envelope) {
        (VaultRevealDecision::Pass, Some(env)) => {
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

    VaultRevealReceipt {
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
        lease_id: None,
        reason: input.reason.clone(),
        timestamp_ms: input.timestamp_ms,
        signer_key_id: None,
        signature_blake3: None,
    }
}

/// Attach a BLAKE3 keyed MAC signature and non-secret key fingerprint to `receipt`.
pub fn sign_reveal_receipt(key: &RevealReceiptSigningKey, receipt: &mut VaultRevealReceipt) {
    let key_id = key.key_id();
    receipt.signer_key_id = Some(key_id);
    receipt.signature_blake3 = Some(compute_reveal_receipt_signature(key, receipt));
}

/// Verify the cryptographic BLAKE3 keyed MAC signature on `receipt` in constant time.
///
/// # Errors
/// Returns [`crate::identity::SecretError::Crypto`] if the signature is missing, malformed, or does
/// not match the canonical receipt fields.
pub fn verify_reveal_receipt_signature(
    key: &RevealReceiptSigningKey,
    receipt: &VaultRevealReceipt,
) -> core::result::Result<(), crate::identity::SecretError> {
    let Some(sig) = receipt.signature_blake3.as_deref() else {
        return Err(crate::identity::SecretError::crypto("reveal receipt is missing signature_blake3"));
    };
    if sig.len() != 64 {
        return Err(crate::identity::SecretError::crypto("reveal receipt signature_blake3 must be 64 hex chars"));
    }
    let expected_key_id = key.key_id();
    if let Some(ref actual_key_id) = receipt.signer_key_id
        && !crate::identity::encoding::ct_eq_str(actual_key_id, &expected_key_id)
    {
        return Err(crate::identity::SecretError::crypto("reveal receipt signer_key_id mismatch"));
    }
    let expected = compute_reveal_receipt_signature(key, receipt);
    if !crate::identity::encoding::ct_eq_str(sig, &expected) {
        return Err(crate::identity::SecretError::crypto("reveal receipt signature verification failed"));
    }
    Ok(())
}

fn compute_reveal_receipt_signature(
    key: &RevealReceiptSigningKey,
    receipt: &VaultRevealReceipt,
) -> alloc::string::String {
    let mut hasher = blake3::Hasher::new_keyed(key.as_bytes());
    hasher.update(REVEAL_RECEIPT_SIG_DOMAIN);
    update_opt_field(&mut hasher, Some(receipt.schema.as_str()));
    update_opt_field(&mut hasher, Some(receipt.receipt_ref.as_str()));
    update_opt_field(&mut hasher, Some(receipt.decision.as_str()));
    let canonical_id = receipt.secret_id.canonical_string();
    update_opt_field(&mut hasher, Some(canonical_id.as_str()));
    update_opt_field(&mut hasher, Some(receipt.secret_ref.as_str()));
    update_opt_field(&mut hasher, Some(receipt.requester_machine.as_str()));
    update_opt_field(&mut hasher, Some(receipt.requester_unit.as_str()));
    hasher.update(&receipt.version.unwrap_or(0).to_be_bytes());
    update_opt_field(&mut hasher, Some(receipt.commitment_ref.as_str()));
    update_opt_field(&mut hasher, Some(receipt.confidential_label.as_str()));
    update_opt_field(&mut hasher, receipt.capability_claim_ref.as_deref());
    update_opt_field(&mut hasher, receipt.lease_id.as_deref());
    update_opt_field(&mut hasher, receipt.reason.as_deref());
    hasher.update(&receipt.timestamp_ms.to_be_bytes());
    update_opt_field(&mut hasher, receipt.signer_key_id.as_deref());
    alloc::string::String::from(hasher.finalize().to_hex().as_str())
}

fn update_opt_field(hasher: &mut blake3::Hasher, value: Option<&str>) {
    match value {
        Some(text) => {
            hasher.update(&[1_u8]);
            hasher.update(&(text.len() as u64).to_be_bytes());
            hasher.update(text.as_bytes());
        }
        None => {
            hasher.update(&[0_u8]);
        }
    }
}
