//! Canonical signed-receipt, key and key-revocation values, and the fixture signature.

use super::model::*;
use crate::denial::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// Identity and key fields hashed into a local fixture receipt signature.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SignatureInput<'a> {
    pub signer: &'a str,
    pub purpose: &'a str,
    pub trust_root: &'a str,
    pub key: &'a str,
}

/// Wraps `input.receipt` in a signed-receipt envelope bound to its canonical ref.
// r[impl molten.evidence_gates.no_std_evidence_proof_kernel]
pub fn sign_receipt(input: &SignReceiptInput<'_>) -> Result<molten_preserves_core::model::PackedValue> {
    if input.signer.trim().is_empty() {
        return Err(KernelError::invalid("signer id must not be empty"));
    }
    if input.trust_root.trim().is_empty() {
        return Err(KernelError::invalid("signed receipt trust root must not be empty"));
    }
    let subject_ref = molten_preserves_core::build::canonical_hash(input.receipt);
    let signature = signature_for(input.receipt, &SignatureInput {
        signer: input.signer,
        purpose: input.purpose,
        trust_root: input.trust_root,
        key: input.key,
    });
    debug_assert!(!subject_ref.is_empty());
    debug_assert!(!signature.is_empty());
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
    crate::refs::require_non_empty(input.key_id, molten_preserves_core::view::FieldLabel("signed receipt key id"))?;
    crate::refs::require_non_empty(input.signer, molten_preserves_core::view::FieldLabel("signed receipt key signer"))?;
    crate::refs::require_non_empty(
        input.trust_root,
        molten_preserves_core::view::FieldLabel("signed receipt key trust root"),
    )?;
    crate::refs::require_non_empty(
        input.key,
        molten_preserves_core::view::FieldLabel("signed receipt verification key"),
    )?;
    debug_assert!(!input.key_id.trim().is_empty());
    debug_assert!(!input.key.trim().is_empty());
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
    crate::refs::require_non_empty(
        input.reason,
        molten_preserves_core::view::FieldLabel("signed receipt key revocation reason"),
    )?;
    debug_assert!(!input.reason.is_empty());
    debug_assert!(!input.reason.trim().is_empty());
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
pub fn signature_for(receipt: &molten_preserves_core::model::PackedValue, input: &SignatureInput<'_>) -> String {
    let mut material = molten_preserves_core::writer::encode_canonical(receipt);
    for (index, part) in [input.signer, input.purpose, input.trust_root, input.key].iter().enumerate() {
        if index > 0 {
            material.push(0);
        }
        material.extend_from_slice(part.as_bytes());
    }
    molten_preserves_core::build::content_ref_from_bytes(&material)
}
