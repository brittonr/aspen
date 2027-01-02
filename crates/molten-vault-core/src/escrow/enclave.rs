//! Hardware attestation evidence verification and ephemeral `<= 15m` lease admission.

/// Untrusted hardware attestation evidence presented by a caller before cryptographic verification.
///
/// Intentionally carries ZERO self-asserted `is_verified` boolean; admission requires verifying
/// this evidence through [`HardwareAttestationVerifierPort`] to obtain a non-constructible
/// [`VerifiedHardwareAttestation`] witness.
#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HardwareAttestationEvidence {
    pub root_kind: super::HardwareAttestationRootKind,
    pub cohort_ref: alloc::string::String,
    pub request_digest_blake3: alloc::string::String,
    pub attestation_payload_bytes: alloc::vec::Vec<u8>,
    pub attested_at_ms: u64,
}

/// Non-constructible, non-deserializable proof witness produced exclusively by
/// [`verify_hardware_attestation`] after a hardware-backed [`HardwareAttestationVerifierPort`]
/// cryptographically verifies [`HardwareAttestationEvidence`].
#[derive(Debug, Eq, PartialEq)]
pub struct VerifiedHardwareAttestation {
    root_kind: super::HardwareAttestationRootKind,
    cohort_ref: alloc::string::String,
    request_digest_blake3: alloc::string::String,
    attestation_digest_blake3: alloc::string::String,
    attested_at_ms: u64,
}

impl VerifiedHardwareAttestation {
    #[must_use]
    pub const fn root_kind(&self) -> super::HardwareAttestationRootKind {
        self.root_kind
    }

    #[must_use]
    pub fn cohort_ref(&self) -> &str {
        &self.cohort_ref
    }

    #[must_use]
    pub fn request_digest_blake3(&self) -> &str {
        &self.request_digest_blake3
    }

    #[must_use]
    pub fn attestation_digest_blake3(&self) -> &str {
        &self.attestation_digest_blake3
    }

    #[must_use]
    pub const fn attested_at_ms(&self) -> u64 {
        self.attested_at_ms
    }
}

/// Cryptographic verification port for hardware attestation evidence (TPM2/UKI quote, Apple
/// Secure Enclave AppAttest/WebAuthn assertion, physical FIDO2/YubiKey PIV attestation, or
/// Android StrongBox key attestation).
pub trait HardwareAttestationVerifierPort {
    /// Returns `true` ONLY when backed by real hardware attestation verification (never a
    /// self-asserted boolean or unsigned stub).
    fn is_hardware_backed_verifier(&self) -> bool;

    /// Cryptographically verify `evidence` against `expected_request_digest_hex`.
    ///
    /// # Errors
    /// Returns [`crate::identity::SecretError::Unauthorized`] on any cryptographic or trust-chain
    /// failure.
    fn verify_hardware_evidence(
        &self,
        evidence: &HardwareAttestationEvidence,
        expected_request_digest_hex: &str,
    ) -> core::result::Result<(), crate::identity::SecretError>;
}

/// Fail-closed default [`HardwareAttestationVerifierPort`] used when no Wave 2 hardware adapter
/// is bound yet. Always denies admission.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct UnwiredHardwareAttestationVerifier;

impl HardwareAttestationVerifierPort for UnwiredHardwareAttestationVerifier {
    fn is_hardware_backed_verifier(&self) -> bool {
        false
    }

    fn verify_hardware_evidence(
        &self,
        _evidence: &HardwareAttestationEvidence,
        _expected_request_digest_hex: &str,
    ) -> core::result::Result<(), crate::identity::SecretError> {
        Err(crate::identity::SecretError::Unauthorized(alloc::string::String::from(
            "hardware attestation verifier port is not wired (fail-closed)",
        )))
    }
}

/// Verify untrusted [`HardwareAttestationEvidence`] through `verifier` using injected `now_ms`
/// and mint the non-constructible [`VerifiedHardwareAttestation`] witness.
///
/// # Errors
/// Returns [`crate::identity::SecretError::Unauthorized`] or
/// [`crate::identity::SecretError::Validation`] if `verifier` is not hardware-backed, payload is
/// empty/oversized, timestamp is stale/future, request digest mismatches, or hardware signature
/// verification fails.
// r[impl molten.authority.ephemeral_hardware_attested_leases]
pub fn verify_hardware_attestation(
    verifier: &dyn HardwareAttestationVerifierPort,
    evidence: &HardwareAttestationEvidence,
    expected_request_digest_hex: &str,
    now_ms: u64,
) -> core::result::Result<VerifiedHardwareAttestation, crate::identity::SecretError> {
    if !verifier.is_hardware_backed_verifier() {
        return Err(crate::identity::SecretError::Unauthorized(alloc::string::String::from(
            "hardware attestation verifier port is not hardware-backed (fail-closed)",
        )));
    }
    crate::identity::validate_slug(crate::identity::FieldName("attestation.cohort_ref"), &evidence.cohort_ref)?;
    let _ = crate::identity::encoding::decode_lower_hex_32(
        &evidence.request_digest_blake3,
        crate::identity::FieldName("attestation.request_digest_blake3"),
    )?;
    if evidence.attestation_payload_bytes.is_empty()
        || (evidence.attestation_payload_bytes.len() as u64) > super::MAX_ATTESTATION_PAYLOAD_BYTES
    {
        return Err(crate::identity::SecretError::Unauthorized(alloc::string::String::from(
            "hardware attestation payload length is out of bounds",
        )));
    }
    if !crate::identity::encoding::ct_eq_str([&evidence.request_digest_blake3, expected_request_digest_hex]) {
        return Err(crate::identity::SecretError::Unauthorized(alloc::string::String::from(
            "hardware attestation request digest does not match request",
        )));
    }
    if evidence.attested_at_ms > now_ms {
        return Err(crate::identity::SecretError::Unauthorized(alloc::string::String::from(
            "hardware attestation timestamp lies in the future",
        )));
    }
    if now_ms.saturating_sub(evidence.attested_at_ms) > super::MAX_ATTESTATION_AGE_MS {
        return Err(crate::identity::SecretError::Unauthorized(alloc::string::String::from(
            "hardware attestation evidence has expired beyond freshness bound",
        )));
    }

    verifier.verify_hardware_evidence(evidence, expected_request_digest_hex)?;

    let mut hasher = blake3::Hasher::new();
    hasher.update(super::ATTESTATION_WITNESS_DOMAIN);
    hasher.update(evidence.root_kind.as_str().as_bytes());
    hasher.update(evidence.cohort_ref.as_bytes());
    hasher.update(evidence.request_digest_blake3.as_bytes());
    hasher.update(&evidence.attested_at_ms.to_le_bytes());
    hasher.update(&evidence.attestation_payload_bytes);
    let attestation_digest_blake3 = alloc::string::String::from(hasher.finalize().to_hex().as_str());

    debug_assert!(evidence.attested_at_ms <= now_ms);
    debug_assert_eq!(attestation_digest_blake3.len(), 64);
    Ok(VerifiedHardwareAttestation {
        root_kind: evidence.root_kind,
        cohort_ref: evidence.cohort_ref.clone(),
        request_digest_blake3: evidence.request_digest_blake3.clone(),
        attestation_digest_blake3,
        attested_at_ms: evidence.attested_at_ms,
    })
}

/// Request evaluated against the `<= 15m` hardware-attested ephemeral lease ceiling.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EphemeralLeaseRequest {
    pub principal: alloc::string::String,
    pub requested_ttl_secs: u64,
    pub is_standing_credential: bool,
    pub request_digest_blake3: alloc::string::String,
    pub hardware_attestation: Option<HardwareAttestationEvidence>,
    pub now_ms: u64,
}

/// Validate a production ephemeral vault lease request fail-closed in `#![no_std]` via
/// `attestation_verifier`.
///
/// Rejects standing credentials, zero TTL, TTL `> 900s` (`15m`), missing evidence, unwired
/// verifier ports, or failed hardware attestation verification.
///
/// # Errors
/// Returns [`crate::identity::SecretError::Unauthorized`] or
/// [`crate::identity::SecretError::Validation`].
// r[impl molten.authority.ephemeral_hardware_attested_leases]
pub fn validate_ephemeral_lease_request(
    request: &EphemeralLeaseRequest,
    attestation_verifier: &dyn HardwareAttestationVerifierPort,
) -> core::result::Result<VerifiedHardwareAttestation, crate::identity::SecretError> {
    crate::identity::validate_slug(crate::identity::FieldName("lease.principal"), &request.principal)?;
    if request.is_standing_credential {
        return Err(crate::identity::SecretError::Unauthorized(alloc::string::String::from(
            "standing credentials are forbidden under zero-trust ephemeral lease policy",
        )));
    }
    if request.requested_ttl_secs == 0 || request.requested_ttl_secs > super::MAX_EPHEMERAL_LEASE_TTL_SECS {
        return Err(crate::identity::SecretError::Unauthorized(alloc::format!(
            "ephemeral capability lease TTL {}s exceeds hard <= {}s (15m) ceiling",
            request.requested_ttl_secs,
            super::MAX_EPHEMERAL_LEASE_TTL_SECS
        )));
    }
    let Some(attestation) = &request.hardware_attestation else {
        return Err(crate::identity::SecretError::Unauthorized(alloc::string::String::from(
            "ephemeral capability lease requires verifiable hardware attestation evidence",
        )));
    };
    debug_assert!(!request.is_standing_credential);
    debug_assert!(request.requested_ttl_secs <= super::MAX_EPHEMERAL_LEASE_TTL_SECS);
    verify_hardware_attestation(attestation_verifier, attestation, &request.request_digest_blake3, request.now_ms)
}

pub(super) const fn domain_matches_attestation_root(
    slot: super::CustodyDomainSlot,
    root: super::HardwareAttestationRootKind,
) -> bool {
    matches!(
        (slot, root),
        (
            super::CustodyDomainSlot::IphoneSecureEnclaveFaceId,
            super::HardwareAttestationRootKind::IphoneSecureEnclaveFaceId
        ) | (
            super::CustodyDomainSlot::MacProAppleSiliconSecureEnclave,
            super::HardwareAttestationRootKind::MacProAppleSiliconSecureEnclave
        ) | (
            super::CustodyDomainSlot::PhysicalFido2YubiKey,
            super::HardwareAttestationRootKind::PhysicalFido2YubiKeyPiv
        ) | (
            super::CustodyDomainSlot::AndroidStrongBoxSecondary,
            super::HardwareAttestationRootKind::AndroidPixelFoldStrongBoxSecondary
        )
    )
}
