//! Shadow-world executable-extent staging and remeasurement gate
//! (`r[aspen.w9.shadow_live_upgrade]`).
//!
//! Independently remeasures candidate executable-extent bytes and invokes an explicit
//! [`ShadowExtentPolicyPort`] for W^X and Mantle producer admission strictly inside an isolated
//! shadow staging slot before any live world promotion. Failures abort staging without touching
//! active executable mappings.

/// Canonical schema identifier for shadow executable-extent staging receipts.
pub const SHADOW_EXTENT_STAGE_SCHEMA_V1: &str = "aspen.shadow-executable-extent-stage.v1";

/// Domain-separation context for deterministic shadow extent staging digests.
pub const SHADOW_EXTENT_STAGE_DOMAIN_V1: &str = "aspen.shadow-executable-extent-stage.v1";

/// Maximum candidate extent payload bytes admitted into shadow staging (16 MiB).
pub const MAX_SHADOW_EXTENT_BYTES: usize = 16 * 1024 * 1024;

const MAX_ID_BYTES: usize = 128;
const BLAKE3_HEX_LEN: usize = 64;

/// Exact typed fail-closed errors for shadow executable-extent staging.
#[derive(Clone, Debug, Eq, PartialEq)]
#[octet::sealed_enum]
pub enum ShadowStageError {
    UnsupportedSchema { schema: String },
    InvalidIdentifier { field: &'static str, value: String },
    InvalidDigest { field: &'static str, value: String },
    EmptyExtentPayload,
    ExtentPayloadTooLarge { observed_bytes: usize, max_bytes: usize },
    RemeasurementDigestMismatch { declared: String, remeasured: String },
    WxEnforcementRequired,
    ProducerAdmissionDenied,
    ReceiptDigestMismatch { expected: String, actual: String },
}

impl std::fmt::Display for ShadowStageError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UnsupportedSchema { schema } => write!(f, "unsupported shadow extent schema '{schema}'"),
            Self::InvalidIdentifier { field, value } => write!(f, "invalid {field} '{value}'"),
            Self::InvalidDigest { field, value } => {
                write!(f, "{field} must be a 64-char lowercase hex BLAKE3 digest, got '{value}'")
            }
            Self::EmptyExtentPayload => write!(f, "shadow executable extent payload cannot be empty"),
            Self::ExtentPayloadTooLarge {
                observed_bytes,
                max_bytes,
            } => write!(f, "shadow executable extent payload {observed_bytes} exceeds bound {max_bytes}"),
            Self::RemeasurementDigestMismatch { declared, remeasured } => {
                write!(f, "shadow extent remeasurement mismatch: declared {declared}, remeasured {remeasured}")
            }
            Self::WxEnforcementRequired => write!(f, "shadow executable extent requires strict Linux W^X enforcement"),
            Self::ProducerAdmissionDenied => write!(f, "Mantle producer admission denied shadow executable extent"),
            Self::ReceiptDigestMismatch { expected, actual } => {
                write!(f, "shadow extent staging receipt_digest mismatch: expected {expected}, actual {actual}")
            }
        }
    }
}

impl std::error::Error for ShadowStageError {}

/// Inputs verified by [`ShadowExtentPolicyPort::verify_wx_and_producer`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ShadowPolicyCheck<'a> {
    pub service_id: &'a str,
    pub semantic_code_ref: &'a str,
    pub remeasured_extent_digest: &'a str,
}

/// Explicit independent port verifying W^X mapping policy and Mantle producer admission.
pub trait ShadowExtentPolicyPort {
    /// Verify Linux W^X enforcement and Mantle producer admission for the remeasured extent digest.
    ///
    /// # Errors
    /// Fails closed with [`ShadowStageError::WxEnforcementRequired`] or
    /// [`ShadowStageError::ProducerAdmissionDenied`].
    fn verify_wx_and_producer(&mut self, check: ShadowPolicyCheck<'_>) -> Result<(), ShadowStageError>;
}

/// Candidate executable-extent bundle presented for isolated shadow-world staging.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ShadowStageRequest<'a> {
    pub service_id: &'a str,
    pub semantic_code_ref: &'a str,
    pub declared_extent_digest: &'a str,
    pub extent_bytes: &'a [u8],
}

/// Deterministic receipt proving an executable extent was independently remeasured for shadow use.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ShadowStageReceipt {
    pub schema: String,
    pub service_id: String,
    pub semantic_code_ref: String,
    pub remeasured_extent_digest: String,
    pub extent_byte_len: u64,
    pub wx_enforced: bool,
    pub staged_for_shadow_only: bool,
    pub receipt_digest: String,
}

/// Independently remeasure and stage a candidate executable extent for shadow-world execution.
///
/// # Errors
/// Fails closed on empty/oversized payload, BLAKE3 remeasurement mismatch, or denied W^X / Mantle
/// producer admission from `policy_port`.
// r[impl aspen.w9.shadow_live_upgrade]
pub fn stage_shadow_payload<P: ShadowExtentPolicyPort>(
    request: &ShadowStageRequest<'_>,
    policy_port: &mut P,
) -> Result<ShadowStageReceipt, ShadowStageError> {
    validate_id(NamedField {
        field: "service_id",
        value: request.service_id,
    })?;
    validate_id(NamedField {
        field: "semantic_code_ref",
        value: request.semantic_code_ref,
    })?;
    validate_hex_64(NamedField {
        field: "declared_extent_digest",
        value: request.declared_extent_digest,
    })?;
    if request.extent_bytes.is_empty() {
        return Err(ShadowStageError::EmptyExtentPayload);
    }
    if request.extent_bytes.len() > MAX_SHADOW_EXTENT_BYTES {
        return Err(ShadowStageError::ExtentPayloadTooLarge {
            observed_bytes: request.extent_bytes.len(),
            max_bytes: MAX_SHADOW_EXTENT_BYTES,
        });
    }

    let remeasured = blake3::hash(request.extent_bytes).to_hex().to_string();
    if remeasured != request.declared_extent_digest {
        return Err(ShadowStageError::RemeasurementDigestMismatch {
            declared: request.declared_extent_digest.to_string(),
            remeasured,
        });
    }

    policy_port.verify_wx_and_producer(ShadowPolicyCheck {
        service_id: request.service_id,
        semantic_code_ref: request.semantic_code_ref,
        remeasured_extent_digest: &remeasured,
    })?;

    let mut receipt = ShadowStageReceipt {
        schema: SHADOW_EXTENT_STAGE_SCHEMA_V1.to_string(),
        service_id: request.service_id.to_string(),
        semantic_code_ref: request.semantic_code_ref.to_string(),
        remeasured_extent_digest: remeasured,
        extent_byte_len: request.extent_bytes.len() as u64,
        wx_enforced: true,
        staged_for_shadow_only: true,
        receipt_digest: String::new(),
    };
    receipt.receipt_digest = compute_receipt_digest(&receipt);
    debug_assert_eq!(receipt.receipt_digest.len(), BLAKE3_HEX_LEN);
    debug_assert!(receipt.wx_enforced && receipt.staged_for_shadow_only);
    Ok(receipt)
}

/// Fail-closed verification of a [`ShadowStageReceipt`].
///
/// # Errors
/// Returns [`ShadowStageError`] on schema drift, missing W^X flag, or tampered receipt digest.
pub fn verify_shadow_stage_receipt(receipt: &ShadowStageReceipt) -> Result<(), ShadowStageError> {
    if receipt.schema != SHADOW_EXTENT_STAGE_SCHEMA_V1 {
        return Err(ShadowStageError::UnsupportedSchema {
            schema: receipt.schema.clone(),
        });
    }
    validate_id(NamedField {
        field: "service_id",
        value: &receipt.service_id,
    })?;
    validate_id(NamedField {
        field: "semantic_code_ref",
        value: &receipt.semantic_code_ref,
    })?;
    validate_hex_64(NamedField {
        field: "remeasured_extent_digest",
        value: &receipt.remeasured_extent_digest,
    })?;
    validate_hex_64(NamedField {
        field: "receipt_digest",
        value: &receipt.receipt_digest,
    })?;
    if !receipt.wx_enforced {
        return Err(ShadowStageError::WxEnforcementRequired);
    }
    let expected = compute_receipt_digest(receipt);
    if receipt.receipt_digest != expected {
        return Err(ShadowStageError::ReceiptDigestMismatch {
            expected,
            actual: receipt.receipt_digest.clone(),
        });
    }
    debug_assert_eq!(receipt.schema, SHADOW_EXTENT_STAGE_SCHEMA_V1);
    debug_assert_eq!(receipt.receipt_digest, expected);
    Ok(())
}

fn compute_receipt_digest(receipt: &ShadowStageReceipt) -> String {
    let mut hasher = blake3::Hasher::new_derive_key(SHADOW_EXTENT_STAGE_DOMAIN_V1);
    update_field(&mut hasher, receipt.schema.as_bytes());
    update_field(&mut hasher, receipt.service_id.as_bytes());
    update_field(&mut hasher, receipt.semantic_code_ref.as_bytes());
    update_field(&mut hasher, receipt.remeasured_extent_digest.as_bytes());
    hasher.update(&receipt.extent_byte_len.to_be_bytes());
    hasher.update(&[u8::from(receipt.wx_enforced), u8::from(receipt.staged_for_shadow_only)]);
    hasher.finalize().to_hex().to_string()
}

fn update_field(hasher: &mut blake3::Hasher, bytes: &[u8]) {
    hasher.update(&(bytes.len() as u64).to_be_bytes());
    hasher.update(bytes);
}

struct NamedField<'a> {
    field: &'static str,
    value: &'a str,
}

fn validate_hex_64(input: NamedField<'_>) -> Result<(), ShadowStageError> {
    let is_valid = input.value.len() == BLAKE3_HEX_LEN
        && input.value.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
    if !is_valid {
        return Err(ShadowStageError::InvalidDigest {
            field: input.field,
            value: input.value.to_string(),
        });
    }
    Ok(())
}

fn validate_id(input: NamedField<'_>) -> Result<(), ShadowStageError> {
    let is_valid = !input.value.is_empty()
        && input.value.len() <= MAX_ID_BYTES
        && input
            .value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b':' | b'/'));
    if !is_valid {
        return Err(ShadowStageError::InvalidIdentifier {
            field: input.field,
            value: input.value.to_string(),
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests;
