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

pub fn verify_signed_receipt(
    value: &molten_preserves_core::model::PackedValue,
    required_purpose: &str,
    trust_root: &str,
    key: &str,
) -> Result<SignedReceipt> {
    verify_signed_receipt_with_policy(value, &VerifySignedReceiptPolicy {
        required_purpose,
        trust_root,
        key,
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
        return Err(EvidenceError::invalid(format!(
            "signed receipt subject ref {} does not match required subject ref {expected_subject_ref}",
            subject.subject_ref
        )));
    }
    let signer = signer_parts(&signed[2])?;
    require_signer(&signer, policy)?;
    let algorithm = required_record_string(&signed[3], "algorithm", "signed receipt algorithm")?;
    if algorithm != super::SIGNATURE_ALGORITHM {
        return Err(EvidenceError::invalid(format!(
            "unsupported signed receipt algorithm {algorithm}; expected {}",
            super::SIGNATURE_ALGORITHM
        )));
    }
    let signature = required_record_string(&signed[4], "signature", "signed receipt signature")?;
    let expected_signature = super::encode::signature_for(
        subject.receipt_value,
        &signer.signer,
        &signer.purpose,
        &signer.trust_root,
        policy.key,
    );
    if signature != expected_signature {
        return Err(EvidenceError::invalid("signed receipt signature verification failed"));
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
        return Err(EvidenceError::invalid(format!(
            "signed receipt signer {} does not match required signer {expected_signer}",
            signer.signer
        )));
    }
    if signer.purpose != policy.required_purpose {
        return Err(EvidenceError::invalid(format!(
            "signed receipt purpose {} does not satisfy required purpose {}",
            signer.purpose, policy.required_purpose
        )));
    }
    if signer.trust_root != policy.trust_root {
        return Err(EvidenceError::invalid(format!(
            "signed receipt trust root {} does not match required trust root {}",
            signer.trust_root, policy.trust_root
        )));
    }
    Ok(())
}

/// A one-line-per-field rendering of an envelope's ref, subject, signer and purpose.
pub fn signed_receipt_summary(value: &molten_preserves_core::model::PackedValue) -> Result<String> {
    let signed =
        crate::lineage::codec::fields::record(value, "signed-receipt-v1", 7, "expected <signed-receipt-v1 ...>")?;
    let subject_record =
        crate::lineage::codec::fields::record(&signed[1], "subject", 2, "signed receipt missing subject record")?;
    let subject_ref = crate::lineage::codec::fields::required_string(&subject_record[0], "signed receipt subject ref")?;
    let signer_record =
        crate::lineage::codec::fields::record(&signed[2], "signer", 3, "signed receipt missing signer record")?;
    let signer = crate::lineage::codec::fields::required_string(&signer_record[0], "signed receipt signer")?;
    let purpose = crate::lineage::codec::fields::required_string(&signer_record[1], "signed receipt purpose")?;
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
    let signed =
        crate::lineage::codec::fields::record(value, "signed-receipt-v1", 7, "expected <signed-receipt-v1 ...>")?;
    require_schema(
        &signed[0],
        "signed receipt schema",
        "signed receipt",
        molten_preserves_core::schema::EVIDENCE_SIGNED_RECEIPT_SCHEMA,
    )?;
    Ok(signed)
}

fn subject_parts(value: &molten_preserves_core::model::PackedValue) -> Result<SubjectParts<'_>> {
    let subject_record =
        crate::lineage::codec::fields::record(value, "subject", 2, "signed receipt missing subject record")?;
    let subject_ref = crate::lineage::codec::fields::required_string(&subject_record[0], "signed receipt subject ref")?;
    let receipt_value = &subject_record[1];
    let actual_ref = molten_preserves_core::build::canonical_hash(receipt_value);
    if actual_ref != subject_ref {
        return Err(EvidenceError::invalid(format!(
            "signed receipt subject ref mismatch: got {subject_ref}, expected {actual_ref}"
        )));
    }
    Ok(SubjectParts {
        subject_ref,
        receipt_value,
    })
}

fn signer_parts(value: &molten_preserves_core::model::PackedValue) -> Result<SignerParts> {
    let signer_record =
        crate::lineage::codec::fields::record(value, "signer", 3, "signed receipt missing signer record")?;
    Ok(SignerParts {
        signer: crate::lineage::codec::fields::required_string(&signer_record[0], "signed receipt signer")?,
        purpose: crate::lineage::codec::fields::required_string(&signer_record[1], "signed receipt purpose")?,
        trust_root: crate::lineage::codec::fields::required_string(&signer_record[2], "signed receipt trust root")?,
    })
}
