//! Shared `#![no_std]` non-constructible hardware-attestation witness layer for Aspen zero-trust
//! and Continuity UCAN lease admission.
//!
//! Untrusted [`UntrustedHardwareAttestationEvidence`] carries ZERO self-asserted verification
//! booleans. Callers MUST pass untrusted evidence through [`verify_hardware_attestation_evidence`]
//! backed by a hardware-backed [`HardwareAttestationVerifierPort`] to mint a
//! [`VerifiedHardwareAttestationWitness`]. The default production port
//! [`UnwiredHardwareAttestationVerifier`] denies fail-closed until a host hardware verifier
//! adapter (TPM2/UKI, Apple Secure Enclave + Face ID, physical FIDO2/YubiKey PIV, or Android
//! StrongBox) is wired.

/// Hard upper bound on production ephemeral capability / Continuity lease TTL in seconds (`15m`).
pub const MAX_EPHEMERAL_LEASE_TTL_SECS: u64 = 900;
/// Maximum allowed age (in seconds) of hardware attestation evidence relative to `now_secs` (5m).
pub const MAX_HARDWARE_ATTESTATION_AGE_SECS: u64 = 300;
/// Maximum byte length of raw hardware attestation payload bytes.
pub const MAX_HARDWARE_ATTESTATION_PAYLOAD_BYTES: u64 = 16_384;
/// Maximum byte length of a hardware attestation cohort reference string.
pub const MAX_COHORT_REF_BYTES: usize = 128;

/// Admitted hardware attestation roots for ephemeral Aspen capability and Continuity UCAN leases.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[octet::sealed_enum]
pub enum HardwareAttestationRootKind {
    Tpm2UkiSiliconToCommit,
    IphoneSecureEnclaveFaceId,
    MacProAppleSiliconSecureEnclave,
    PhysicalFido2YubiKeyPiv,
    AndroidPixelFoldStrongBoxSecondary,
}

impl HardwareAttestationRootKind {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Tpm2UkiSiliconToCommit => "tpm2-uki-silicon-to-commit",
            Self::IphoneSecureEnclaveFaceId => "iphone-secure-enclave-faceid",
            Self::MacProAppleSiliconSecureEnclave => "mac-pro-apple-silicon-secure-enclave",
            Self::PhysicalFido2YubiKeyPiv => "physical-fido2-yubikey-piv",
            Self::AndroidPixelFoldStrongBoxSecondary => "android-pixel-fold-strongbox-secondary",
        }
    }
}

/// Untrusted hardware/biometric attestation evidence presented before cryptographic verification.
///
/// Intentionally carries ZERO `is_verified` boolean. Raw `attestation_payload_bytes` are hashed
/// into the witness digest and are NEVER serialized into Preserves admission receipts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UntrustedHardwareAttestationEvidence {
    pub root_kind: HardwareAttestationRootKind,
    pub cohort_ref: alloc::string::String,
    pub request_digest_ref: alloc::string::String,
    pub attestation_payload_bytes: alloc::vec::Vec<u8>,
    pub attested_at_secs: u64,
}

/// Typed fail-closed error emitted when hardware attestation verification fails.
#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum HardwareAttestationError {
    UnwiredHardwareVerifier,
    InvalidCohortRef,
    InvalidRequestDigestRef,
    PayloadLengthOutOfBounds,
    RequestDigestMismatch,
    TimestampInFuture,
    AttestationExpired,
    CryptographicVerificationFailed(alloc::string::String),
}

impl core::fmt::Display for HardwareAttestationError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::UnwiredHardwareVerifier => {
                f.write_str("hardware attestation verifier port is not hardware-backed or unwired (fail-closed)")
            }
            Self::InvalidCohortRef => f.write_str("hardware attestation cohort_ref is invalid"),
            Self::InvalidRequestDigestRef => {
                f.write_str("hardware attestation request_digest_ref is not canonical blake3")
            }
            Self::PayloadLengthOutOfBounds => f.write_str("hardware attestation payload length is out of bounds"),
            Self::RequestDigestMismatch => {
                f.write_str("hardware attestation request_digest_ref does not match expected request digest")
            }
            Self::TimestampInFuture => f.write_str("hardware attestation timestamp lies in the future"),
            Self::AttestationExpired => f.write_str("hardware attestation evidence exceeded freshness bound"),
            Self::CryptographicVerificationFailed(msg) => {
                write!(f, "hardware attestation cryptographic verification failed: {msg}")
            }
        }
    }
}

impl core::error::Error for HardwareAttestationError {}

/// Asymmetric hardware attestation verification port implemented by host/platform shells.
pub trait HardwareAttestationVerifierPort {
    /// Returns `true` ONLY when backed by real hardware attestation verification.
    fn is_hardware_backed(&self) -> bool;

    /// Cryptographically verify `evidence` bound to `expected_request_digest_ref`.
    fn verify_hardware_attestation(
        &self,
        evidence: &UntrustedHardwareAttestationEvidence,
        expected_request_digest_ref: &str,
    ) -> core::result::Result<(), HardwareAttestationError>;
}

/// Fail-closed default [`HardwareAttestationVerifierPort`] refusing admission until a real
/// hardware attestation adapter is wired.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct UnwiredHardwareAttestationVerifier;

impl HardwareAttestationVerifierPort for UnwiredHardwareAttestationVerifier {
    fn is_hardware_backed(&self) -> bool {
        false
    }

    fn verify_hardware_attestation(
        &self,
        _evidence: &UntrustedHardwareAttestationEvidence,
        _expected_request_digest_ref: &str,
    ) -> core::result::Result<(), HardwareAttestationError> {
        Err(HardwareAttestationError::UnwiredHardwareVerifier)
    }
}

/// Non-constructible, non-deserializable proof witness minted exclusively by
/// [`verify_hardware_attestation_evidence`] after a hardware-backed
/// [`HardwareAttestationVerifierPort`] verifies [`UntrustedHardwareAttestationEvidence`].
///
/// ```compile_fail
/// use molten_capability_authority_core::zero_trust::VerifiedHardwareAttestationWitness;
///
/// fn try_parse<T: core::str::FromStr>(raw: &str) -> Result<T, T::Err> {
///     raw.parse()
/// }
/// let _ = try_parse::<VerifiedHardwareAttestationWitness>("forged");
/// ```
///
/// ```compile_fail
/// use molten_capability_authority_core::zero_trust::VerifiedHardwareAttestationWitness;
/// use molten_preserves_core::model::PackedValue;
///
/// fn try_decode<T: TryFrom<PackedValue>>(value: PackedValue) -> Result<T, T::Error> {
///     T::try_from(value)
/// }
/// let _ = try_decode::<VerifiedHardwareAttestationWitness>(PackedValue::string("forged"));
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifiedHardwareAttestationWitness {
    root_kind: HardwareAttestationRootKind,
    cohort_ref: alloc::string::String,
    request_digest_ref: alloc::string::String,
    attestation_digest_ref: alloc::string::String,
    attested_at_secs: u64,
}

impl VerifiedHardwareAttestationWitness {
    #[must_use]
    pub const fn root_kind(&self) -> HardwareAttestationRootKind {
        self.root_kind
    }

    #[must_use]
    pub fn cohort_ref(&self) -> &str {
        &self.cohort_ref
    }

    #[must_use]
    pub fn request_digest_ref(&self) -> &str {
        &self.request_digest_ref
    }

    #[must_use]
    pub fn attestation_digest_ref(&self) -> &str {
        &self.attestation_digest_ref
    }

    #[must_use]
    pub const fn attested_at_secs(&self) -> u64 {
        self.attested_at_secs
    }

    /// Returns `true` iff this witness matches `expected_request_digest_ref` in constant time.
    #[must_use]
    pub fn matches_request_digest(&self, expected_request_digest_ref: &str) -> bool {
        molten_preserves_core::kamacite_v2::constant_time_eq(
            self.request_digest_ref.as_bytes(),
            expected_request_digest_ref.as_bytes(),
        )
    }

    /// Returns `true` iff this witness is fresh (not future-dated and within
    /// [`MAX_HARDWARE_ATTESTATION_AGE_SECS`]) at injected logical time `now_secs`.
    #[must_use]
    pub const fn is_fresh_at(&self, now_secs: u64) -> bool {
        self.attested_at_secs <= now_secs
            && now_secs.saturating_sub(self.attested_at_secs) <= MAX_HARDWARE_ATTESTATION_AGE_SECS
    }
}

/// Cryptographically verifies untrusted [`UntrustedHardwareAttestationEvidence`] via `verifier`
/// at injected time `now_secs` and mints [`VerifiedHardwareAttestationWitness`].
// r[impl molten.authority.ephemeral_hardware_attested_leases]
// r[impl molten.authority.biometric_ucan_lease_binding]
pub fn verify_hardware_attestation_evidence(
    verifier: &dyn HardwareAttestationVerifierPort,
    evidence: &UntrustedHardwareAttestationEvidence,
    expected_request_digest_ref: &str,
    now_secs: u64,
) -> core::result::Result<VerifiedHardwareAttestationWitness, HardwareAttestationError> {
    if !verifier.is_hardware_backed() {
        return Err(HardwareAttestationError::UnwiredHardwareVerifier);
    }
    if !is_valid_cohort_ref(&evidence.cohort_ref) {
        return Err(HardwareAttestationError::InvalidCohortRef);
    }
    if molten_preserves_core::identity::validate_ref(&evidence.request_digest_ref).is_err()
        || molten_preserves_core::identity::validate_ref(expected_request_digest_ref).is_err()
    {
        return Err(HardwareAttestationError::InvalidRequestDigestRef);
    }
    if evidence.attestation_payload_bytes.is_empty()
        || (evidence.attestation_payload_bytes.len() as u64) > MAX_HARDWARE_ATTESTATION_PAYLOAD_BYTES
    {
        return Err(HardwareAttestationError::PayloadLengthOutOfBounds);
    }
    if !molten_preserves_core::kamacite_v2::constant_time_eq(
        evidence.request_digest_ref.as_bytes(),
        expected_request_digest_ref.as_bytes(),
    ) {
        return Err(HardwareAttestationError::RequestDigestMismatch);
    }
    if evidence.attested_at_secs > now_secs {
        return Err(HardwareAttestationError::TimestampInFuture);
    }
    if now_secs.saturating_sub(evidence.attested_at_secs) > MAX_HARDWARE_ATTESTATION_AGE_SECS {
        return Err(HardwareAttestationError::AttestationExpired);
    }

    verifier.verify_hardware_attestation(evidence, expected_request_digest_ref)?;

    // Hash the verified evidence into a canonical Preserves digest without retaining raw payload
    // bytes on the witness or in any downstream receipt.
    let payload_record = molten_preserves_core::build::record("verified-hw-attestation-v1", alloc::vec![
        molten_preserves_core::build::string(evidence.root_kind.as_str()),
        molten_preserves_core::build::string(&evidence.cohort_ref),
        molten_preserves_core::build::string(&evidence.request_digest_ref),
        molten_preserves_core::build::u64_value(evidence.attested_at_secs),
        molten_preserves_core::model::PackedValue::ByteString(evidence.attestation_payload_bytes.clone()),
    ]);
    let attestation_digest_ref = molten_preserves_core::build::canonical_hash(&payload_record);
    debug_assert!(evidence.attested_at_secs <= now_secs);
    debug_assert!(!attestation_digest_ref.is_empty());

    Ok(VerifiedHardwareAttestationWitness {
        root_kind: evidence.root_kind,
        cohort_ref: evidence.cohort_ref.clone(),
        request_digest_ref: evidence.request_digest_ref.clone(),
        attestation_digest_ref,
        attested_at_secs: evidence.attested_at_secs,
    })
}

pub(crate) fn is_valid_cohort_ref(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= MAX_COHORT_REF_BYTES
        && value.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b':'))
}
