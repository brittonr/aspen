//! Signed-receipt verification against a purpose, trust root and key.

use super::fields::*;
use super::model::*;
use crate::denial::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// The subject, signer, purpose and trust root an envelope claims, before its signature is checked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct SignedReceiptEnvelope {
    pub(super) subject_ref: String,
    pub(super) signer: String,
    pub(super) purpose: String,
    pub(super) trust_root: String,
}

struct SubjectParts<'a> {
    subject_ref: String,
    receipt_value: &'a molten_preserves_core::model::PackedValue,
}

struct SignerParts {
    signer: String,
    purpose: String,
    trust_root: String,
}

/// Purpose, trust root, and verification key for checking a signed receipt without extra policy
/// bounds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReceiptVerificationScope<'a> {
    pub required_purpose: &'a str,
    pub trust_root: &'a str,
    pub key: &'a str,
}

pub fn verify_signed_receipt(
    value: &molten_preserves_core::model::PackedValue,
    scope: &ReceiptVerificationScope<'_>,
) -> Result<SignedReceipt> {
    verify_signed_receipt_with_policy(value, &VerifySignedReceiptPolicy {
        required_purpose: scope.required_purpose,
        trust_root: scope.trust_root,
        key: scope.key,
        expected_signer: None,
        expected_subject_ref: None,
    })
}

// r[impl molten.evidence_gates.no_std_evidence_proof_kernel]
pub fn verify_signed_receipt_with_policy(
    value: &molten_preserves_core::model::PackedValue,
    policy: &VerifySignedReceiptPolicy<'_>,
) -> Result<SignedReceipt> {
    let signed = envelope_fields(value)?;
    let subject = subject_parts(&signed[1])?;
    if let Some(expected_subject_ref) = policy.expected_subject_ref
        && subject.subject_ref != expected_subject_ref
    {
        return Err(KernelError::invalid(format!(
            "signed receipt subject ref {} does not match required subject ref {expected_subject_ref}",
            subject.subject_ref
        )));
    }
    let signer = signer_parts(&signed[2])?;
    require_signer(&signer, policy)?;
    let algorithm = required_record_string(&signed[3], molten_preserves_core::view::RecordField {
        record: "algorithm",
        field: "signed receipt algorithm",
    })?;
    if algorithm != super::SIGNATURE_ALGORITHM {
        return Err(KernelError::invalid(format!(
            "unsupported signed receipt algorithm {algorithm}; expected {}",
            super::SIGNATURE_ALGORITHM
        )));
    }
    let signature = required_record_string(&signed[4], molten_preserves_core::view::RecordField {
        record: "signature",
        field: "signed receipt signature",
    })?;
    let expected_signature = super::encode::signature_for(subject.receipt_value, &super::encode::SignatureInput {
        signer: &signer.signer,
        purpose: &signer.purpose,
        trust_root: &signer.trust_root,
        key: policy.key,
    });
    if signature != expected_signature {
        return Err(KernelError::invalid("signed receipt signature verification failed"));
    }
    let parents = parent_refs(&signed[5])?;
    let checks = parse_signed_checks(&signed[6])?;
    for name in [
        "subject-ref-binding",
        "signature-covers-canonical-receipt",
        "parent-receipt-refs",
        "signed-receipt-is-evidence-only",
    ] {
        require_signed_check(&checks, name)?;
    }
    debug_assert_eq!(algorithm, super::SIGNATURE_ALGORITHM);
    debug_assert_eq!(signature, expected_signature);
    Ok(SignedReceipt {
        envelope_ref: molten_preserves_core::build::canonical_hash(value),
        subject_ref: subject.subject_ref,
        signer: signer.signer,
        purpose: signer.purpose,
        trust_root: signer.trust_root,
        algorithm,
        parents,
    })
}

fn require_signer(signer: &SignerParts, policy: &VerifySignedReceiptPolicy<'_>) -> Result<()> {
    if let Some(expected_signer) = policy.expected_signer
        && signer.signer != expected_signer
    {
        return Err(KernelError::invalid(format!(
            "signed receipt signer {} does not match required signer {expected_signer}",
            signer.signer
        )));
    }
    if signer.purpose != policy.required_purpose {
        return Err(KernelError::invalid(format!(
            "signed receipt purpose {} does not satisfy required purpose {}",
            signer.purpose, policy.required_purpose
        )));
    }
    if signer.trust_root != policy.trust_root {
        return Err(KernelError::invalid(format!(
            "signed receipt trust root {} does not match required trust root {}",
            signer.trust_root, policy.trust_root
        )));
    }
    debug_assert_eq!(signer.purpose, policy.required_purpose);
    debug_assert_eq!(signer.trust_root, policy.trust_root);
    Ok(())
}

/// A one-line-per-field rendering of an envelope's ref, subject, signer and purpose.
pub fn signed_receipt_summary(value: &molten_preserves_core::model::PackedValue) -> Result<String> {
    let signed = crate::lineage::codec::fields::record(value, crate::lineage::codec::fields::RecordShape {
        label: "signed-receipt-v1",
        arity: 7,
        missing: "expected <signed-receipt-v1 ...>",
    })?;
    let subject_record =
        crate::lineage::codec::fields::record(&signed[1], crate::lineage::codec::fields::RecordShape {
            label: "subject",
            arity: 2,
            missing: "signed receipt missing subject record",
        })?;
    let subject_ref = crate::lineage::codec::fields::required_string(&subject_record[0], "signed receipt subject ref")?;
    let signer_record =
        crate::lineage::codec::fields::record(&signed[2], crate::lineage::codec::fields::RecordShape {
            label: "signer",
            arity: 3,
            missing: "signed receipt missing signer record",
        })?;
    let signer = crate::lineage::codec::fields::required_string(&signer_record[0], "signed receipt signer")?;
    let purpose = crate::lineage::codec::fields::required_string(&signer_record[1], "signed receipt purpose")?;
    debug_assert!(!subject_ref.is_empty());
    debug_assert!(!signer.is_empty());
    Ok(format!(
        "signed receipt {}\nsubject={}\nsigner={}\npurpose={}",
        molten_preserves_core::build::canonical_hash(value),
        subject_ref,
        signer,
        purpose
    ))
}

/// The claims of an envelope whose schema and subject binding hold.
pub(super) fn signed_receipt_envelope(
    value: &molten_preserves_core::model::PackedValue,
) -> Result<SignedReceiptEnvelope> {
    let signed = envelope_fields(value)?;
    let subject = subject_parts(&signed[1])?;
    let signer = signer_parts(&signed[2])?;
    Ok(SignedReceiptEnvelope {
        subject_ref: subject.subject_ref,
        signer: signer.signer,
        purpose: signer.purpose,
        trust_root: signer.trust_root,
    })
}

fn envelope_fields(
    value: &molten_preserves_core::model::PackedValue,
) -> Result<&[molten_preserves_core::model::PackedValue]> {
    let signed = crate::lineage::codec::fields::record(value, crate::lineage::codec::fields::RecordShape {
        label: "signed-receipt-v1",
        arity: 7,
        missing: "expected <signed-receipt-v1 ...>",
    })?;
    require_schema(&signed[0], SchemaSpec {
        field: "signed receipt schema",
        what: "signed receipt",
        expected: molten_preserves_core::schema::EVIDENCE_SIGNED_RECEIPT_SCHEMA,
    })?;
    Ok(signed)
}

fn subject_parts(value: &molten_preserves_core::model::PackedValue) -> Result<SubjectParts<'_>> {
    let subject_record = crate::lineage::codec::fields::record(value, crate::lineage::codec::fields::RecordShape {
        label: "subject",
        arity: 2,
        missing: "signed receipt missing subject record",
    })?;
    let subject_ref = crate::lineage::codec::fields::required_string(&subject_record[0], "signed receipt subject ref")?;
    let receipt_value = &subject_record[1];
    let actual_ref = molten_preserves_core::build::canonical_hash(receipt_value);
    if actual_ref != subject_ref {
        return Err(KernelError::invalid(format!(
            "signed receipt subject ref mismatch: got {subject_ref}, expected {actual_ref}"
        )));
    }
    Ok(SubjectParts {
        subject_ref,
        receipt_value,
    })
}

fn signer_parts(value: &molten_preserves_core::model::PackedValue) -> Result<SignerParts> {
    let signer_record = crate::lineage::codec::fields::record(value, crate::lineage::codec::fields::RecordShape {
        label: "signer",
        arity: 3,
        missing: "signed receipt missing signer record",
    })?;
    Ok(SignerParts {
        signer: crate::lineage::codec::fields::required_string(&signer_record[0], "signed receipt signer")?,
        purpose: crate::lineage::codec::fields::required_string(&signer_record[1], "signed receipt purpose")?,
        trust_root: crate::lineage::codec::fields::required_string(&signer_record[2], "signed receipt trust root")?,
    })
}
