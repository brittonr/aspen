//! Plaintext-free canonical unseal receipts and domain-separated BLAKE3 digest verification.

use super::*;

/// Non-sensitive binding entry embedded in [`SiliconToCommitReceipt`].
#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SignerBindingReceipt {
    pub signer_id: alloc::string::String,
    pub suite_kind: alloc::string::String,
    pub key_commitment_hex: alloc::string::String,
    pub key_binding_digest: alloc::string::String,
}

/// Plaintext-free canonical receipt binding measured UKI, GF(256) threshold quorum, and unsealed
/// signer identities.
#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SiliconToCommitReceipt {
    pub schema: alloc::string::String,
    pub status: UkiThresholdStatus,
    pub status_line: alloc::string::String,
    pub machine_id: alloc::string::String,
    pub uki_generation_id: u64,
    pub measured_uki_blake3: Option<alloc::string::String>,
    pub threshold_k: u8,
    pub shares_presented: usize,
    pub kek_commitment_hex: Option<alloc::string::String>,
    pub signer_bindings: alloc::vec::Vec<SignerBindingReceipt>,
    pub receipt_digest: alloc::string::String,
}

impl SiliconToCommitReceipt {
    /// Returns `true` iff this receipt represents a full `UKI_THRESHOLD_STATUS=UNSEALED_ATTESTED`
    /// outcome covering Mantle Ed25519 quorum, Noble LMS/HSS, and Lattice UCAN signers.
    #[must_use]
    pub fn has_complete_signer_triad(&self) -> bool {
        let has_mantle = self.signer_bindings.iter().any(|b| b.suite_kind == "mantle_ed25519_quorum");
        let has_noble = self.signer_bindings.iter().any(|b| b.suite_kind == "noble_lms_hss");
        let has_ucan = self.signer_bindings.iter().any(|b| b.suite_kind == "lattice_ucan");
        self.status.is_unsealed_attested() && has_mantle && has_noble && has_ucan
    }
}

/// Fail-closed verification of a serialized [`SiliconToCommitReceipt`].
///
/// # Errors
/// Returns [`crate::identity::SecretError::Validation`] if schema, status line, digest fields, or
/// `receipt_digest` do not match canonical recomputation.
pub fn verify_silicon_to_commit_receipt(
    receipt: &SiliconToCommitReceipt,
) -> core::result::Result<(), crate::identity::SecretError> {
    if receipt.schema != SILICON_TO_COMMIT_RECEIPT_SCHEMA {
        return Err(crate::identity::SecretError::validation("unsupported silicon-to-commit receipt schema"));
    }
    if receipt.status_line != receipt.status.status_line() {
        return Err(crate::identity::SecretError::validation(
            "silicon-to-commit status_line disagrees with status enum",
        ));
    }
    crate::identity::validate_slug(crate::identity::FieldName("receipt.machine_id"), &receipt.machine_id)?;
    let _digest = crate::identity::encoding::decode_lower_hex_32(
        &receipt.receipt_digest,
        crate::identity::FieldName("receipt_digest"),
    )?;
    if receipt.status.is_unsealed_attested() {
        let Some(ref uki) = receipt.measured_uki_blake3 else {
            return Err(crate::identity::SecretError::validation(
                "UNSEALED_ATTESTED receipt must carry measured_uki_blake3",
            ));
        };
        let _uki =
            crate::identity::encoding::decode_lower_hex_32(uki, crate::identity::FieldName("measured_uki_blake3"))?;
        let Some(ref kek_hex) = receipt.kek_commitment_hex else {
            return Err(crate::identity::SecretError::validation(
                "UNSEALED_ATTESTED receipt must carry kek_commitment_hex",
            ));
        };
        let _kek =
            crate::identity::encoding::decode_lower_hex_32(kek_hex, crate::identity::FieldName("kek_commitment_hex"))?;
        if receipt.threshold_k < crate::threshold::MIN_THRESHOLD_K
            || receipt.shares_presented < usize::from(receipt.threshold_k)
        {
            return Err(crate::identity::SecretError::validation(
                "UNSEALED_ATTESTED receipt must satisfy shares_presented >= threshold_k >= 2",
            ));
        }
    }
    let recomputed = compute_receipt_digest(receipt);
    if !crate::identity::encoding::ct_eq_str([&recomputed, &receipt.receipt_digest]) {
        return Err(crate::identity::SecretError::validation("silicon-to-commit receipt_digest verification failed"));
    }
    debug_assert_eq!(receipt.schema, SILICON_TO_COMMIT_RECEIPT_SCHEMA);
    debug_assert!(crate::identity::encoding::ct_eq_str([&recomputed, &receipt.receipt_digest]));
    Ok(())
}

pub(super) struct ReceiptBuildInput<'a> {
    pub status: UkiThresholdStatus,
    pub machine_id: &'a str,
    pub uki_generation_id: u64,
    pub measured_uki_blake3: Option<alloc::string::String>,
    pub threshold_k: u8,
    pub shares_presented: usize,
    pub kek_commitment_hex: Option<alloc::string::String>,
    pub signer_bindings: alloc::vec::Vec<SignerBindingReceipt>,
}

pub(super) fn build_receipt(input: ReceiptBuildInput<'_>) -> SiliconToCommitReceipt {
    let mut receipt = SiliconToCommitReceipt {
        schema: alloc::string::String::from(SILICON_TO_COMMIT_RECEIPT_SCHEMA),
        status: input.status,
        status_line: alloc::string::String::from(input.status.status_line()),
        machine_id: alloc::string::String::from(input.machine_id),
        uki_generation_id: input.uki_generation_id,
        measured_uki_blake3: input.measured_uki_blake3,
        threshold_k: input.threshold_k,
        shares_presented: input.shares_presented,
        kek_commitment_hex: input.kek_commitment_hex,
        signer_bindings: input.signer_bindings,
        receipt_digest: alloc::string::String::new(),
    };
    receipt.receipt_digest = compute_receipt_digest(&receipt);
    receipt
}

pub(super) struct SignerBindingInput<'a> {
    pub(super) uki_blake3: &'a str,
    pub(super) kek_commitment_hex: &'a str,
    pub(super) signer_id: &'a str,
    pub(super) suite: &'a SignerSuite,
    pub(super) key_commitment_hex: &'a str,
}

pub(super) fn compute_signer_binding_digest(input: SignerBindingInput<'_>) -> alloc::string::String {
    let mut hasher = blake3::Hasher::new();
    hasher.update(SIGNER_BINDING_DOMAIN);
    hasher = update_len_prefixed(hasher, input.uki_blake3.as_bytes());
    hasher = update_len_prefixed(hasher, input.kek_commitment_hex.as_bytes());
    hasher = update_len_prefixed(hasher, input.signer_id.as_bytes());
    hasher = update_len_prefixed(hasher, input.suite.kind_label().as_bytes());
    hasher = update_len_prefixed(hasher, input.key_commitment_hex.as_bytes());
    let digest = *hasher.finalize().as_bytes();
    let hex = crate::identity::encoding::encode_lower_hex(&digest);
    debug_assert_eq!(hex.len(), 64);
    debug_assert_eq!(digest.len(), 32);
    hex
}

fn compute_receipt_digest(receipt: &SiliconToCommitReceipt) -> alloc::string::String {
    let mut hasher = blake3::Hasher::new();
    hasher.update(UNSEAL_RECEIPT_DOMAIN);
    hasher = update_len_prefixed(hasher, receipt.schema.as_bytes());
    hasher = update_len_prefixed(hasher, receipt.status.as_str().as_bytes());
    hasher = update_len_prefixed(hasher, receipt.status_line.as_bytes());
    hasher = update_len_prefixed(hasher, receipt.machine_id.as_bytes());
    hasher.update(&receipt.uki_generation_id.to_le_bytes());
    hasher = update_opt_str(hasher, receipt.measured_uki_blake3.as_deref());
    hasher.update(&[receipt.threshold_k]);
    let shares_u64 = widen_usize(receipt.shares_presented);
    hasher.update(&shares_u64.to_le_bytes());
    hasher = update_opt_str(hasher, receipt.kek_commitment_hex.as_deref());
    let binding_count = widen_usize(receipt.signer_bindings.len());
    hasher.update(&binding_count.to_le_bytes());
    for binding in &receipt.signer_bindings {
        hasher = update_len_prefixed(hasher, binding.signer_id.as_bytes());
        hasher = update_len_prefixed(hasher, binding.suite_kind.as_bytes());
        hasher = update_len_prefixed(hasher, binding.key_commitment_hex.as_bytes());
        hasher = update_len_prefixed(hasher, binding.key_binding_digest.as_bytes());
    }
    let digest = *hasher.finalize().as_bytes();
    let hex = crate::identity::encoding::encode_lower_hex(&digest);
    debug_assert_eq!(hex.len(), 64);
    debug_assert_eq!(digest.len(), 32);
    hex
}

fn update_opt_str(mut hasher: blake3::Hasher, value: Option<&str>) -> blake3::Hasher {
    match value {
        Some(text) => {
            hasher.update(&[1]);
            update_len_prefixed(hasher, text.as_bytes())
        }
        None => {
            hasher.update(&[0]);
            hasher
        }
    }
}

pub(super) fn update_len_prefixed(mut hasher: blake3::Hasher, data: &[u8]) -> blake3::Hasher {
    let len = widen_usize(data.len());
    hasher.update(&len.to_le_bytes());
    hasher.update(data);
    hasher
}

const fn widen_usize(value: usize) -> u64 {
    const { assert!(usize::BITS <= u64::BITS) };
    value as u64
}
