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
pub enum ShadowExtentError {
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

impl std::fmt::Display for ShadowExtentError {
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

impl std::error::Error for ShadowExtentError {}

/// Explicit independent port verifying W^X mapping policy and Mantle producer admission.
pub trait ShadowExtentPolicyPort {
    /// Verify Linux W^X enforcement and Mantle producer admission for the remeasured extent digest.
    ///
    /// # Errors
    /// Fails closed with [`ShadowExtentError::WxEnforcementRequired`] or
    /// [`ShadowExtentError::ProducerAdmissionDenied`].
    fn verify_wx_and_producer(
        &mut self,
        service_id: &str,
        semantic_code_ref: &str,
        remeasured_extent_digest: &str,
    ) -> Result<(), ShadowExtentError>;
}

/// Candidate executable-extent bundle presented for isolated shadow-world staging.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ShadowExtentStageRequest<'a> {
    pub service_id: &'a str,
    pub semantic_code_ref: &'a str,
    pub declared_extent_digest: &'a str,
    pub extent_bytes: &'a [u8],
}

/// Deterministic receipt proving an executable extent was independently remeasured for shadow use.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ShadowExtentStageReceipt {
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
pub fn stage_shadow_executable_extent<P: ShadowExtentPolicyPort>(
    request: &ShadowExtentStageRequest<'_>,
    policy_port: &mut P,
) -> Result<ShadowExtentStageReceipt, ShadowExtentError> {
    validate_id("service_id", request.service_id)?;
    validate_id("semantic_code_ref", request.semantic_code_ref)?;
    validate_hex_64("declared_extent_digest", request.declared_extent_digest)?;
    if request.extent_bytes.is_empty() {
        return Err(ShadowExtentError::EmptyExtentPayload);
    }
    if request.extent_bytes.len() > MAX_SHADOW_EXTENT_BYTES {
        return Err(ShadowExtentError::ExtentPayloadTooLarge {
            observed_bytes: request.extent_bytes.len(),
            max_bytes: MAX_SHADOW_EXTENT_BYTES,
        });
    }

    let remeasured = blake3::hash(request.extent_bytes).to_hex().to_string();
    if remeasured != request.declared_extent_digest {
        return Err(ShadowExtentError::RemeasurementDigestMismatch {
            declared: request.declared_extent_digest.to_string(),
            remeasured,
        });
    }

    policy_port.verify_wx_and_producer(request.service_id, request.semantic_code_ref, &remeasured)?;

    let mut receipt = ShadowExtentStageReceipt {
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
    Ok(receipt)
}

/// Fail-closed verification of a [`ShadowExtentStageReceipt`].
///
/// # Errors
/// Returns [`ShadowExtentError`] on schema drift, missing W^X flag, or tampered receipt digest.
pub fn verify_shadow_extent_stage_receipt(receipt: &ShadowExtentStageReceipt) -> Result<(), ShadowExtentError> {
    if receipt.schema != SHADOW_EXTENT_STAGE_SCHEMA_V1 {
        return Err(ShadowExtentError::UnsupportedSchema {
            schema: receipt.schema.clone(),
        });
    }
    validate_id("service_id", &receipt.service_id)?;
    validate_id("semantic_code_ref", &receipt.semantic_code_ref)?;
    validate_hex_64("remeasured_extent_digest", &receipt.remeasured_extent_digest)?;
    validate_hex_64("receipt_digest", &receipt.receipt_digest)?;
    if !receipt.wx_enforced {
        return Err(ShadowExtentError::WxEnforcementRequired);
    }
    let expected = compute_receipt_digest(receipt);
    if receipt.receipt_digest != expected {
        return Err(ShadowExtentError::ReceiptDigestMismatch {
            expected,
            actual: receipt.receipt_digest.clone(),
        });
    }
    Ok(())
}

fn compute_receipt_digest(receipt: &ShadowExtentStageReceipt) -> String {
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

fn validate_hex_64(field: &'static str, value: &str) -> Result<(), ShadowExtentError> {
    let is_valid =
        value.len() == BLAKE3_HEX_LEN && value.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
    if !is_valid {
        return Err(ShadowExtentError::InvalidDigest {
            field,
            value: value.to_string(),
        });
    }
    Ok(())
}

fn validate_id(field: &'static str, value: &str) -> Result<(), ShadowExtentError> {
    let is_valid = !value.is_empty()
        && value.len() <= MAX_ID_BYTES
        && value.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b':' | b'/'));
    if !is_valid {
        return Err(ShadowExtentError::InvalidIdentifier {
            field,
            value: value.to_string(),
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, Copy)]
    enum StubPolicyOutcome {
        Admit,
        DenyWx,
        DenyProducer,
    }

    struct StubExtentPolicy(StubPolicyOutcome);

    impl ShadowExtentPolicyPort for StubExtentPolicy {
        fn verify_wx_and_producer(
            &mut self,
            _service_id: &str,
            _semantic_code_ref: &str,
            _remeasured_extent_digest: &str,
        ) -> Result<(), ShadowExtentError> {
            match self.0 {
                StubPolicyOutcome::Admit => Ok(()),
                StubPolicyOutcome::DenyWx => Err(ShadowExtentError::WxEnforcementRequired),
                StubPolicyOutcome::DenyProducer => Err(ShadowExtentError::ProducerAdmissionDenied),
            }
        }
    }

    #[test]
    // r[verify aspen.w9.shadow_live_upgrade]
    fn stages_valid_shadow_extent_and_rejects_tampering_or_missing_wx() -> Result<(), ShadowExtentError> {
        let payload = b"ELF-shadow-candidate-v2-bytes";
        let digest = blake3::hash(payload).to_hex().to_string();

        let receipt = stage_shadow_executable_extent(
            &ShadowExtentStageRequest {
                service_id: "svc-ledger",
                semantic_code_ref: "mantle:code:svc-ledger:v2",
                declared_extent_digest: &digest,
                extent_bytes: payload,
            },
            &mut StubExtentPolicy(StubPolicyOutcome::Admit),
        )?;
        assert!(receipt.staged_for_shadow_only);
        assert_eq!(verify_shadow_extent_stage_receipt(&receipt), Ok(()));

        // Tampered payload fails remeasurement.
        let wrong_digest = blake3::hash(b"different").to_hex().to_string();
        assert_eq!(
            stage_shadow_executable_extent(
                &ShadowExtentStageRequest {
                    service_id: "svc-ledger",
                    semantic_code_ref: "mantle:code:svc-ledger:v2",
                    declared_extent_digest: &wrong_digest,
                    extent_bytes: payload,
                },
                &mut StubExtentPolicy(StubPolicyOutcome::Admit),
            ),
            Err(ShadowExtentError::RemeasurementDigestMismatch {
                declared: wrong_digest,
                remeasured: digest.clone(),
            })
        );

        // Missing W^X fails closed via policy port.
        assert_eq!(
            stage_shadow_executable_extent(
                &ShadowExtentStageRequest {
                    service_id: "svc-ledger",
                    semantic_code_ref: "mantle:code:svc-ledger:v2",
                    declared_extent_digest: &digest,
                    extent_bytes: payload,
                },
                &mut StubExtentPolicy(StubPolicyOutcome::DenyWx),
            ),
            Err(ShadowExtentError::WxEnforcementRequired)
        );

        // Denied producer fails closed via policy port.
        assert_eq!(
            stage_shadow_executable_extent(
                &ShadowExtentStageRequest {
                    service_id: "svc-ledger",
                    semantic_code_ref: "mantle:code:svc-ledger:v2",
                    declared_extent_digest: &digest,
                    extent_bytes: payload,
                },
                &mut StubExtentPolicy(StubPolicyOutcome::DenyProducer),
            ),
            Err(ShadowExtentError::ProducerAdmissionDenied)
        );

        // Tampered receipt fails verification.
        let mut tampered = receipt;
        tampered.extent_byte_len += 1;
        assert!(matches!(
            verify_shadow_extent_stage_receipt(&tampered),
            Err(ShadowExtentError::ReceiptDigestMismatch { .. })
        ));
        Ok(())
    }
}
