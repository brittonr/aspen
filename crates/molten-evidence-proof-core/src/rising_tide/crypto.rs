//! Cryptographic key/signature helpers, canonical encoding primitives, and shared receipt
//! rejection records for Rising-Tide verification.
// pqc-interop-quarantine: Rising-Tide v1 Ed25519 receipt verification interop pending ML-DSA-87
// receipt v2 migration

const BLAKE3_HEX_LEN: usize = 64;
const ED25519_PUBKEY_HEX_LEN: usize = 64;
const ED25519_SIG_HEX_LEN: usize = 128;

/// Why an individual receipt could not be admitted for promotion or matrix verification.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    serde::Serialize,
    serde::Deserialize
)]
#[serde(rename_all = "snake_case")]
pub enum ReceiptRejectionReason {
    InvalidFields,
    EmptyNonClaims,
    InvalidSignature,
    UntrustedSigner,
    TamperedContentHash,
    GenerationMismatch,
    GitRevMismatch,
    UnexpectedRepo,
    TtlExpired,
    StatusNotVerified,
    ProvenanceSubstitution,
    SlotCapacityExceeded,
}

/// Audit record of a receipt rejected during promotion or matrix evaluation.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct RejectedReceipt {
    pub receipt_blake3: alloc::string::String,
    pub repo: alloc::string::String,
    pub host: alloc::string::String,
    pub provenance_class: super::RisingTideProvenanceClass,
    pub reason: ReceiptRejectionReason,
    pub detail: alloc::string::String,
}

/// Renders an Ed25519 verifying key as a canonical 64-char lowercase hex key identifier.
pub fn verifying_key_id(key: &ed25519_dalek::VerifyingKey) -> alloc::string::String {
    encode_hex(&key.to_bytes())
}

/// Parses an Ed25519 verifying key from either `<64-hex>` or `ed25519:<64-hex>`.
pub fn parse_verifying_key_id(raw: &str) -> Result<ed25519_dalek::VerifyingKey, super::RisingTideError> {
    let hex_part = raw.strip_prefix("ed25519:").unwrap_or(raw);
    if hex_part.len() != ED25519_PUBKEY_HEX_LEN {
        return Err(super::RisingTideError::InvalidSignerKeyId(alloc::format!(
            "expected {ED25519_PUBKEY_HEX_LEN} lowercase hex chars, got {}",
            hex_part.len()
        )));
    }
    let bytes: [u8; 32] = decode_lowercase_hex_array(hex_part)
        .map_err(|detail| super::RisingTideError::InvalidSignerKeyId(alloc::string::String::from(detail)))?;
    ed25519_dalek::VerifyingKey::from_bytes(&bytes)
        .map_err(|error| super::RisingTideError::InvalidSignerKeyId(alloc::format!("{error}")))
}

pub(super) fn verify_receipt_integrity_and_trust(
    receipt: &super::RisingTideReceipt,
    trusted_pubkeys: &[ed25519_dalek::VerifyingKey],
) -> Result<ed25519_dalek::VerifyingKey, super::RisingTideError> {
    if trusted_pubkeys.is_empty() {
        return Err(super::RisingTideError::EmptyTrustedKeyset);
    }
    receipt.validate_fields()?;
    let claimed_key = parse_verifying_key_id(&receipt.signer_key_id)?;
    let pinned_key = trusted_pubkeys
        .iter()
        .find(|candidate| {
            molten_preserves_core::kamacite_v2::constant_time_eq(candidate.as_bytes(), claimed_key.as_bytes())
        })
        .ok_or_else(|| super::RisingTideError::UntrustedSigner(receipt.signer_key_id.clone()))?;
    receipt.verify_signature_with_key(pinned_key)?;
    Ok(*pinned_key)
}

pub(super) fn map_integrity_error(error: &super::RisingTideError) -> ReceiptRejectionReason {
    match error {
        super::RisingTideError::EmptyNonClaims | super::RisingTideError::BlankNonClaim { .. } => {
            ReceiptRejectionReason::EmptyNonClaims
        }
        super::RisingTideError::InvalidSignature(_) | super::RisingTideError::InvalidSignerKeyId(_) => {
            ReceiptRejectionReason::InvalidSignature
        }
        super::RisingTideError::EmptyTrustedKeyset | super::RisingTideError::UntrustedSigner(_) => {
            ReceiptRejectionReason::UntrustedSigner
        }
        _ => ReceiptRejectionReason::InvalidFields,
    }
}

pub(super) fn is_key_trusted(key: &ed25519_dalek::VerifyingKey, trusted: &[ed25519_dalek::VerifyingKey]) -> bool {
    let target = key.to_bytes();
    trusted.iter().any(|candidate| candidate.to_bytes() == target)
}

pub(super) fn verify_ed25519_strict(
    key: &ed25519_dalek::VerifyingKey,
    payload: &[u8],
    signature_hex: &str,
) -> Result<(), super::RisingTideError> {
    if signature_hex.len() != ED25519_SIG_HEX_LEN {
        return Err(super::RisingTideError::InvalidSignature(alloc::format!(
            "expected {ED25519_SIG_HEX_LEN} lowercase hex chars, got {}",
            signature_hex.len()
        )));
    }
    let sig_bytes: [u8; 64] = decode_lowercase_hex_array(signature_hex)
        .map_err(|detail| super::RisingTideError::InvalidSignature(alloc::string::String::from(detail)))?;
    let signature = ed25519_dalek::Signature::from_bytes(&sig_bytes);
    key.verify_strict(payload, &signature)
        .map_err(|error| super::RisingTideError::InvalidSignature(alloc::format!("{error}")))
}

pub(super) fn dedup_classes(
    classes: &[super::RisingTideProvenanceClass],
) -> alloc::vec::Vec<super::RisingTideProvenanceClass> {
    let mut unique = alloc::collections::BTreeSet::new();
    for &class in classes {
        unique.insert(class);
    }
    unique.into_iter().collect()
}

pub(super) fn require_non_empty(
    value: &str,
    field: molten_preserves_core::view::FieldLabel<'static>,
) -> Result<(), super::RisingTideError> {
    if value.trim().is_empty() {
        Err(super::RisingTideError::EmptyField(field.as_str()))
    } else {
        Ok(())
    }
}

pub(super) fn validate_non_claims(non_claims: &[alloc::string::String]) -> Result<(), super::RisingTideError> {
    if non_claims.is_empty() {
        return Err(super::RisingTideError::EmptyNonClaims);
    }
    for (index, item) in non_claims.iter().enumerate() {
        if item.trim().is_empty() {
            return Err(super::RisingTideError::BlankNonClaim { index });
        }
    }
    Ok(())
}

pub fn validate_blake3_hex(
    value: &str,
    field: molten_preserves_core::view::FieldLabel<'static>,
) -> Result<(), super::RisingTideError> {
    let field = field.as_str();
    if value.len() != BLAKE3_HEX_LEN {
        return Err(super::RisingTideError::InvalidHexDigest {
            field,
            detail: "must be exactly 64 lowercase hex characters",
        });
    }
    if !value.bytes().all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte)) {
        return Err(super::RisingTideError::InvalidHexDigest {
            field,
            detail: "must contain only lowercase hex digits 0-9a-f",
        });
    }
    Ok(())
}

pub(super) fn push_len_prefixed_str(mut buf: alloc::vec::Vec<u8>, value: &str) -> alloc::vec::Vec<u8> {
    buf.extend_from_slice(&(value.len() as u64).to_le_bytes());
    buf.extend_from_slice(value.as_bytes());
    buf
}

pub(super) fn push_opt_str(mut buf: alloc::vec::Vec<u8>, value: Option<&str>) -> alloc::vec::Vec<u8> {
    match value {
        None => {
            buf.push(0u8);
            buf
        }
        Some(text) => {
            buf.push(1u8);
            push_len_prefixed_str(buf, text)
        }
    }
}

pub(super) fn push_str_slice(mut buf: alloc::vec::Vec<u8>, values: &[alloc::string::String]) -> alloc::vec::Vec<u8> {
    buf.extend_from_slice(&(values.len() as u64).to_le_bytes());
    for item in values {
        buf = push_len_prefixed_str(buf, item);
    }
    buf
}

pub(super) fn encode_hex(bytes: &[u8]) -> alloc::string::String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut out = alloc::string::String::with_capacity(bytes.len().saturating_mul(2));
    for &byte in bytes {
        out.push(DIGITS[usize::from(byte >> 4)] as char);
        out.push(DIGITS[usize::from(byte & 0x0f)] as char);
    }
    out
}

fn decode_lowercase_hex_array<const N: usize>(hex: &str) -> Result<[u8; N], &'static str> {
    let bytes = hex.as_bytes();
    if bytes.len() != N.saturating_mul(2) {
        return Err("unexpected hex length");
    }
    let mut out = [0u8; N];
    for (index, slot) in out.iter_mut().enumerate() {
        let high = decode_lowercase_nibble(bytes[index.saturating_mul(2)])?;
        let low = decode_lowercase_nibble(bytes[index.saturating_mul(2).saturating_add(1)])?;
        *slot = (high << 4) | low;
    }
    Ok(out)
}

fn decode_lowercase_nibble(byte: u8) -> Result<u8, &'static str> {
    match byte {
        b'0'..=b'9' => Ok(byte.saturating_sub(b'0')),
        b'a'..=b'f' => Ok(byte.saturating_sub(b'a').saturating_add(10)),
        _ => Err("must contain only lowercase hex digits 0-9a-f"),
    }
}
