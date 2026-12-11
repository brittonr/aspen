//! Canonical signed-receipt, key and key-revocation values, and the fixture signature.

use super::model::*;
use crate::denial::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// Wraps `input.receipt` in a signed-receipt envelope bound to its canonical ref.
// r[impl molten.evidence_gates.no_std_evidence_proof_kernel]
pub fn sign_receipt(input: &SignReceiptInput<'_>) -> Result<molten_preserves_core::model::PackedValue> {
    if input.signer.trim().is_empty() {
        return Err(EvidenceError::invalid("signer id must not be empty"));
    }
    if input.trust_root.trim().is_empty() {
        return Err(EvidenceError::invalid("signed receipt trust root must not be empty"));
    }
    let subject_ref = molten_preserves_core::build::canonical_hash(input.receipt);
    let signature = signature_for(input.receipt, input.signer, input.purpose, input.trust_root, input.key);
    Ok(molten_preserves_core::build::record("signed-receipt-v1", vec![
        molten_preserves_core::build::string(molten_preserves_core::schema::EVIDENCE_SIGNED_RECEIPT_SCHEMA),
        molten_preserves_core::build::record("subject", vec![
            molten_preserves_core::build::string(&subject_ref),
            input.receipt.clone(),
        ]),
        molten_preserves_core::build::record("signer", vec![
            molten_preserves_core::build::string(input.signer),
            molten_preserves_core::build::string(input.purpose),
            molten_preserves_core::build::string(input.trust_root),
        ]),
        molten_preserves_core::build::record("algorithm", vec![molten_preserves_core::build::string(
            super::SIGNATURE_ALGORITHM,
        )]),
        molten_preserves_core::build::record("signature", vec![molten_preserves_core::build::string(&signature)]),
        molten_preserves_core::build::record("parents", vec![molten_preserves_core::build::sequence(
            input.parents.iter().map(molten_preserves_core::build::string).collect(),
        )]),
        molten_preserves_core::build::checks_value(&[
            ("subject-ref-binding", "pass"),
            ("signature-covers-canonical-receipt", "pass"),
            ("parent-receipt-refs", "pass"),
            ("signed-receipt-is-evidence-only", "pass"),
        ]),
    ]))
}

pub fn signed_receipt_key_value(
    input: &SignedReceiptKeyInput<'_>,
) -> Result<molten_preserves_core::model::PackedValue> {
    crate::refs::require_non_empty(input.key_id, "signed receipt key id")?;
    crate::refs::require_non_empty(input.signer, "signed receipt key signer")?;
    crate::refs::require_non_empty(input.trust_root, "signed receipt key trust root")?;
    crate::refs::require_non_empty(input.key, "signed receipt verification key")?;
    Ok(molten_preserves_core::build::record("signed-receipt-key-v1", vec![
        molten_preserves_core::build::string(molten_preserves_core::schema::EVIDENCE_SIGNED_RECEIPT_KEY_SCHEMA),
        molten_preserves_core::build::record("identity", vec![
            molten_preserves_core::build::string(input.key_id),
            molten_preserves_core::build::string(input.signer),
            molten_preserves_core::build::string(input.trust_root),
        ]),
        molten_preserves_core::build::record("verification-key", vec![
            molten_preserves_core::build::string(super::SIGNATURE_ALGORITHM),
            molten_preserves_core::build::string(input.key),
        ]),
        molten_preserves_core::build::record("status", vec![
            molten_preserves_core::build::string(super::SIGNED_RECEIPT_KEY_STATUS_CURRENT),
            molten_preserves_core::build::u64_value(input.generation),
        ]),
        molten_preserves_core::build::record("predecessor", vec![molten_preserves_core::build::optional_ref_value(
            input.predecessor_ref,
        )]),
        molten_preserves_core::build::checks_value(&[
            ("key-id-bound", "pass"),
            ("key-material-bound", "pass"),
            ("key-record-is-evidence-only", "pass"),
        ]),
    ]))
}

pub fn signed_receipt_key_revocation_value(
    input: &SignedReceiptKeyRevocationInput<'_>,
) -> Result<molten_preserves_core::model::PackedValue> {
    crate::refs::require_non_empty(input.reason, "signed receipt key revocation reason")?;
    Ok(molten_preserves_core::build::record("signed-receipt-key-revocation-v1", vec![
        molten_preserves_core::build::string(
            molten_preserves_core::schema::EVIDENCE_SIGNED_RECEIPT_KEY_REVOCATION_SCHEMA,
        ),
        molten_preserves_core::build::record("key", vec![
            molten_preserves_core::build::string(&input.key.key_ref),
            molten_preserves_core::build::string(&input.key.key_id),
            molten_preserves_core::build::string(&input.key.signer),
            molten_preserves_core::build::string(&input.key.trust_root),
        ]),
        molten_preserves_core::build::record("reason", vec![molten_preserves_core::build::string(input.reason)]),
        molten_preserves_core::build::record("superseded-by", vec![molten_preserves_core::build::optional_ref_value(
            input.superseded_by,
        )]),
        molten_preserves_core::build::checks_value(&[
            ("key-ref-bound", "pass"),
            ("key-revocation-currentness-bound", "pass"),
            ("key-revocation-is-evidence-only", "pass"),
        ]),
    ]))
}

/// The [`SIGNATURE_ALGORITHM`](super::SIGNATURE_ALGORITHM) signature: the `blake3:` ref of the
/// receipt's canonical bytes followed by `signer \0 purpose \0 trust_root \0 key`.
pub fn signature_for(
    receipt: &molten_preserves_core::model::PackedValue,
    signer: &str,
    purpose: &str,
    trust_root: &str,
    key: &str,
) -> String {
    let mut material = molten_preserves_core::writer::encode_canonical(receipt);
    for (index, part) in [signer, purpose, trust_root, key].iter().enumerate() {
        if index > 0 {
            material.push(0);
        }
        material.extend_from_slice(part.as_bytes());
    }
    molten_preserves_core::build::content_ref_from_bytes(&material)
}
