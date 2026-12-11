//! Verification keys, key revocations, and keyring selection of the one current unrevoked key.

use super::check::*;
use super::fields::*;
use super::model::*;
use crate::denial::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// Verifies a signed receipt with the one current, unrevoked keyring key its envelope selects.
// r[impl molten.evidence_gates.no_std_evidence_proof_kernel]
pub fn verify_signed_receipt_with_keyring_policy(
    value: &molten_preserves_core::model::PackedValue,
    policy: &VerifySignedReceiptKeyringPolicy<'_>,
) -> Result<SignedReceiptWithKey> {
    let envelope = signed_receipt_envelope(value)?;
    require_envelope(&envelope, policy)?;
    let key = select_key(&envelope, policy)?;
    let receipt = verify_signed_receipt_with_policy(value, &VerifySignedReceiptPolicy {
        required_purpose: policy.required_purpose,
        trust_root: policy.trust_root,
        key: &key.key,
        expected_signer: Some(&key.signer),
        expected_subject_ref: policy.expected_subject_ref,
    })?;
    Ok(SignedReceiptWithKey {
        receipt,
        key_ref: key.key_ref.clone(),
        key_id: key.key_id.clone(),
    })
}

pub fn parse_signed_receipt_key(value: &molten_preserves_core::model::PackedValue) -> Result<SignedReceiptKey> {
    let fields = crate::lineage::codec::fields::record(
        value,
        "signed-receipt-key-v1",
        6,
        "expected <signed-receipt-key-v1 ...>",
    )?;
    require_schema(
        &fields[0],
        "signed receipt key schema",
        "signed receipt key",
        molten_preserves_core::schema::EVIDENCE_SIGNED_RECEIPT_KEY_SCHEMA,
    )?;
    let identity =
        crate::lineage::codec::fields::record(&fields[1], "identity", 3, "signed receipt key missing identity record")?;
    let key_fields = crate::lineage::codec::fields::record(
        &fields[2],
        "verification-key",
        2,
        "signed receipt key missing verification-key record",
    )?;
    let algorithm = crate::lineage::codec::fields::required_string(&key_fields[0], "signed receipt key algorithm")?;
    if algorithm != super::SIGNATURE_ALGORITHM {
        return Err(EvidenceError::invalid(format!(
            "unsupported signed receipt key algorithm {algorithm}; expected {}",
            super::SIGNATURE_ALGORITHM
        )));
    }
    let status =
        crate::lineage::codec::fields::record(&fields[3], "status", 2, "signed receipt key missing status record")?;
    let predecessor = crate::lineage::codec::fields::record(
        &fields[4],
        "predecessor",
        1,
        "signed receipt key missing predecessor record",
    )?;
    let checks = parse_signed_checks(&fields[5])?;
    for name in ["key-id-bound", "key-material-bound", "key-record-is-evidence-only"] {
        require_signed_check(&checks, name)?;
    }
    Ok(SignedReceiptKey {
        key_ref: molten_preserves_core::build::canonical_hash(value),
        key_id: crate::lineage::codec::fields::required_string(&identity[0], "signed receipt key id")?,
        signer: crate::lineage::codec::fields::required_string(&identity[1], "signed receipt key signer")?,
        trust_root: crate::lineage::codec::fields::required_string(&identity[2], "signed receipt key trust root")?,
        key: crate::lineage::codec::fields::required_string(&key_fields[1], "signed receipt key material")?,
        status: crate::lineage::codec::fields::required_string(&status[0], "signed receipt key status")?,
        generation: required_u64(&status[1], "signed receipt key generation")?,
        predecessor_ref: crate::lineage::codec::fields::optional_ref(
            &predecessor[0],
            "signed receipt key predecessor",
            "expected <some ref> or <none> for signed receipt key predecessor",
        )?,
    })
}

pub fn parse_signed_receipt_key_revocation(
    value: &molten_preserves_core::model::PackedValue,
) -> Result<SignedReceiptKeyRevocation> {
    let fields = crate::lineage::codec::fields::record(
        value,
        "signed-receipt-key-revocation-v1",
        5,
        "expected <signed-receipt-key-revocation-v1 ...>",
    )?;
    require_schema(
        &fields[0],
        "signed receipt key revocation schema",
        "signed receipt key revocation",
        molten_preserves_core::schema::EVIDENCE_SIGNED_RECEIPT_KEY_REVOCATION_SCHEMA,
    )?;
    let key_fields = crate::lineage::codec::fields::record(
        &fields[1],
        "key",
        4,
        "signed receipt key revocation missing key record",
    )?;
    let superseded = crate::lineage::codec::fields::record(
        &fields[3],
        "superseded-by",
        1,
        "signed receipt key revocation missing superseded-by record",
    )?;
    let checks = parse_signed_checks(&fields[4])?;
    for name in [
        "key-ref-bound",
        "key-revocation-currentness-bound",
        "key-revocation-is-evidence-only",
    ] {
        require_signed_check(&checks, name)?;
    }
    Ok(SignedReceiptKeyRevocation {
        revocation_ref: molten_preserves_core::build::canonical_hash(value),
        key_ref: crate::lineage::codec::fields::required_string(&key_fields[0], "signed receipt revoked key ref")?,
        key_id: crate::lineage::codec::fields::required_string(&key_fields[1], "signed receipt revoked key id")?,
        signer: crate::lineage::codec::fields::required_string(&key_fields[2], "signed receipt revoked key signer")?,
        trust_root: crate::lineage::codec::fields::required_string(
            &key_fields[3],
            "signed receipt revoked key trust root",
        )?,
        reason: required_record_string(&fields[2], "reason", "signed receipt key revocation reason")?,
        superseded_by: crate::lineage::codec::fields::optional_ref(
            &superseded[0],
            "signed receipt key superseded-by ref",
            "expected <some ref> or <none> for signed receipt key superseded-by ref",
        )?,
    })
}

fn require_envelope(envelope: &SignedReceiptEnvelope, policy: &VerifySignedReceiptKeyringPolicy<'_>) -> Result<()> {
    if envelope.purpose != policy.required_purpose {
        return Err(EvidenceError::invalid(format!(
            "signed receipt purpose {} does not satisfy required purpose {}",
            envelope.purpose, policy.required_purpose
        )));
    }
    if envelope.trust_root != policy.trust_root {
        return Err(EvidenceError::invalid(format!(
            "signed receipt trust root {} does not match required trust root {}",
            envelope.trust_root, policy.trust_root
        )));
    }
    if let Some(expected_signer) = policy.expected_signer
        && envelope.signer != expected_signer
    {
        return Err(EvidenceError::invalid(format!(
            "signed receipt signer {} does not match required signer {expected_signer}",
            envelope.signer
        )));
    }
    if let Some(expected_subject_ref) = policy.expected_subject_ref
        && envelope.subject_ref != expected_subject_ref
    {
        return Err(EvidenceError::invalid(format!(
            "signed receipt subject ref {} does not match required subject ref {expected_subject_ref}",
            envelope.subject_ref
        )));
    }
    Ok(())
}

fn select_key<'a>(
    envelope: &SignedReceiptEnvelope,
    policy: &'a VerifySignedReceiptKeyringPolicy<'a>,
) -> Result<&'a SignedReceiptKey> {
    let mut matches = Vec::with_capacity(policy.keys.len().min(super::MAX_SIGNED_KEY_RECORDS));
    for key in policy.keys.iter().filter(|key| key_matches(envelope, policy, key)) {
        require_room(matches.len(), super::MAX_SIGNED_KEY_RECORDS, "signed receipt keyring matches")?;
        matches.push(key);
    }
    if matches.is_empty() {
        return Err(EvidenceError::invalid(format!(
            "signed receipt keyring has no key for signer {} trust-root {}{}{}",
            envelope.signer,
            envelope.trust_root,
            policy.required_key_ref.map_or_else(String::new, |value| format!(" key-ref {value}")),
            policy.required_key_id.map_or_else(String::new, |value| format!(" key-id {value}"))
        )));
    }
    eligible_key(envelope, policy, matches)
}

fn key_matches(
    envelope: &SignedReceiptEnvelope,
    policy: &VerifySignedReceiptKeyringPolicy<'_>,
    key: &SignedReceiptKey,
) -> bool {
    key.signer == envelope.signer
        && key.trust_root == envelope.trust_root
        && policy.required_key_ref.is_none_or(|required| key.key_ref == required)
        && policy.required_key_id.is_none_or(|required| key.key_id == required)
}

/// Why `key` cannot sign: a non-current status or a revocation naming it.
fn blocked_reason(policy: &VerifySignedReceiptKeyringPolicy<'_>, key: &SignedReceiptKey) -> Option<String> {
    if key.status != super::SIGNED_RECEIPT_KEY_STATUS_CURRENT {
        return Some(format!("key {} status is {}", key.key_ref, key.status));
    }
    policy
        .revocations
        .iter()
        .find(|revocation| revocation.key_ref == key.key_ref)
        .map(|revocation| format!("key {} is revoked by {}", key.key_ref, revocation.revocation_ref))
}

fn eligible_key<'a>(
    envelope: &SignedReceiptEnvelope,
    policy: &VerifySignedReceiptKeyringPolicy<'_>,
    matches: Vec<&'a SignedReceiptKey>,
) -> Result<&'a SignedReceiptKey> {
    let mut eligible = Vec::with_capacity(matches.len());
    let mut blocked_reasons = Vec::with_capacity(matches.len());
    for key in matches {
        match blocked_reason(policy, key) {
            Some(reason) => {
                require_room(
                    blocked_reasons.len(),
                    super::MAX_SIGNED_KEY_RECORDS,
                    "signed receipt keyring blocked key diagnostics",
                )?;
                blocked_reasons.push(reason);
            }
            None => {
                require_room(eligible.len(), super::MAX_SIGNED_KEY_RECORDS, "signed receipt keyring eligible keys")?;
                eligible.push(key);
            }
        }
    }
    match eligible.as_slice() {
        [] => Err(EvidenceError::invalid(format!(
            "signed receipt keyring has no current unrevoked key for signer {} trust-root {}: {}",
            envelope.signer,
            envelope.trust_root,
            blocked_reasons.join("; ")
        ))),
        [key] => Ok(*key),
        _ => Err(EvidenceError::invalid(format!(
            "signed receipt keyring matched {} current keys; specify --key-ref or --key-id",
            eligible.len()
        ))),
    }
}
