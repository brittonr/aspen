//! Signed evidence receipts and keyrings.
//!
//! Signing, verification and keyring selection live in `molten-evidence-proof-core`; this shell
//! keeps the `preserves::IOValue` signatures its callers use, converting through the rail bridge.

pub use molten_evidence_proof_core::signed::PASS_EVIDENCE_PURPOSE;
pub use molten_evidence_proof_core::signed::SIGNATURE_ALGORITHM;
pub use molten_evidence_proof_core::signed::SIGNED_RECEIPT_KEY_STATUS_CURRENT;
pub use molten_evidence_proof_core::signed::SignedReceipt;
pub use molten_evidence_proof_core::signed::SignedReceiptKey;
pub use molten_evidence_proof_core::signed::SignedReceiptKeyInput;
pub use molten_evidence_proof_core::signed::SignedReceiptKeyRevocation;
pub use molten_evidence_proof_core::signed::SignedReceiptKeyRevocationInput;
pub use molten_evidence_proof_core::signed::SignedReceiptWithKey;
pub use molten_evidence_proof_core::signed::VerifySignedReceiptKeyringPolicy;
pub use molten_evidence_proof_core::signed::VerifySignedReceiptPolicy;

type IoValue = preserves::IOValue;
type Result<T> = crate::error::Result<T>;

/// The receipt to sign, in the shell's `IOValue` form.
pub type SignReceiptInput<'a> = molten_evidence_proof_core::signed::SignReceiptInput<'a, IoValue>;

pub(crate) fn packed(value: &IoValue) -> Result<molten_preserves_core::model::PackedValue> {
    crate::preserves_rail::packed_from_iovalue(value)
}

pub(crate) fn unpacked(value: &molten_preserves_core::model::PackedValue) -> Result<IoValue> {
    crate::preserves_rail::iovalue_from_packed(value)
}

/// Converts a kernel refusal into the shell's `Failure`, keeping its class and text: invalid
/// artifacts stay `InvalidHarness` (through `Failure::from_kernel`) and divergences stay
/// `HarnessDivergence`.
pub(crate) fn evidence_failure(error: molten_evidence_proof_core::error::EvidenceError) -> crate::error::Failure {
    match error {
        molten_evidence_proof_core::error::EvidenceError::Divergence(divergence) => {
            crate::error::Failure::harness_divergence(crate::error::HarnessDivergence::new(
                divergence.kind,
                divergence.step,
                divergence.expected,
                divergence.actual,
                divergence.detail,
            ))
        }
        invalid => crate::error::Failure::from_kernel(invalid),
    }
}

pub fn sign_receipt(input: &SignReceiptInput<'_>) -> Result<IoValue> {
    let receipt = packed(input.receipt)?;
    let signed =
        molten_evidence_proof_core::signed::sign_receipt(&molten_evidence_proof_core::signed::SignReceiptInput {
            receipt: &receipt,
            signer: input.signer,
            purpose: input.purpose,
            trust_root: input.trust_root,
            key: input.key,
            parents: input.parents,
        })
        .map_err(evidence_failure)?;
    unpacked(&signed)
}

pub fn signed_receipt_key_value(input: &SignedReceiptKeyInput<'_>) -> Result<IoValue> {
    unpacked(&molten_evidence_proof_core::signed::signed_receipt_key_value(input).map_err(evidence_failure)?)
}

pub fn signed_receipt_key_revocation_value(input: &SignedReceiptKeyRevocationInput<'_>) -> Result<IoValue> {
    let value = molten_evidence_proof_core::signed::signed_receipt_key_revocation_value(input);
    unpacked(&value.map_err(evidence_failure)?)
}

pub fn parse_signed_receipt_key(value: &IoValue) -> Result<SignedReceiptKey> {
    molten_evidence_proof_core::signed::parse_signed_receipt_key(&packed(value)?).map_err(evidence_failure)
}

pub fn parse_signed_receipt_key_revocation(value: &IoValue) -> Result<SignedReceiptKeyRevocation> {
    molten_evidence_proof_core::signed::parse_signed_receipt_key_revocation(&packed(value)?).map_err(evidence_failure)
}

pub fn verify_signed_receipt(
    value: &IoValue,
    required_purpose: &str,
    trust_root: &str,
    key: &str,
) -> Result<SignedReceipt> {
    molten_evidence_proof_core::signed::verify_signed_receipt(&packed(value)?, required_purpose, trust_root, key)
        .map_err(evidence_failure)
}

pub fn verify_signed_receipt_with_policy(
    value: &IoValue,
    policy: &VerifySignedReceiptPolicy<'_>,
) -> Result<SignedReceipt> {
    molten_evidence_proof_core::signed::verify_signed_receipt_with_policy(&packed(value)?, policy)
        .map_err(evidence_failure)
}

pub fn verify_signed_receipt_with_keyring_policy(
    value: &IoValue,
    policy: &VerifySignedReceiptKeyringPolicy<'_>,
) -> Result<SignedReceiptWithKey> {
    molten_evidence_proof_core::signed::verify_signed_receipt_with_keyring_policy(&packed(value)?, policy)
        .map_err(evidence_failure)
}

pub fn signed_receipt_summary(value: &IoValue) -> Result<String> {
    molten_evidence_proof_core::signed::signed_receipt_summary(&packed(value)?).map_err(evidence_failure)
}

#[cfg(test)]
mod tests;
