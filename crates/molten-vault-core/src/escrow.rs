//! Pure `#![no_std]` `2-of-4` hardware/physical threshold root custody, ephemeral hardware-attested
//! capability lease validation (`<= 15m` TTL), and FROST quorum-receipt verification contracts.
//!
//! # Honest Cryptographic Scope & Non-Claims
//! - Cluster KEK `2-of-4` splitting and reconstruction execute natively via
//!   [`crate::threshold::split_kek`] and [`crate::threshold::combine_cluster_kek`] (GF(256) Shamir
//!   with injected entropy, BLAKE3 commitments, and `ZeroizeOnDrop`).
//! - Hardware attestation verification MUST pass through [`HardwareAttestationVerifierPort`] to
//!   construct the non-deserializable [`VerifiedHardwareAttestation`] witness. Raw untrusted
//!   [`HardwareAttestationEvidence`] carries zero self-asserted verification booleans, and
//!   [`UnwiredHardwareAttestationVerifier`] denies fail-closed until Wave 2 hardware adapters are
//!   bound.
//! - `Cargo.lock` contains no third-party Schnorr/FROST elliptic-curve crate (`0` new crates
//!   mandated). FROST partial/aggregated signature verification sits behind
//!   [`FrostSignatureVerifierPort`] with explicit [`FrostCryptoNonClaim`] declarations.

/// Required quorum threshold `k` for root custody (`2-of-4`).
pub const ROOT_CUSTODY_THRESHOLD_K: u8 = 2;
/// Total primary hardware/physical root custody slots (`2-of-4`).
pub const ROOT_CUSTODY_TOTAL_N: u8 = 4;
/// Hard upper bound on production ephemeral Aspen Capability lease TTL in seconds (`15m`).
pub const MAX_EPHEMERAL_LEASE_TTL_SECS: u64 = 900;
/// Hard upper bound on production ephemeral Aspen Capability lease TTL in milliseconds (`15m`).
pub const MAX_EPHEMERAL_LEASE_TTL_MS: u64 = 900_000;
/// Maximum allowed hardware-attestation freshness skew in milliseconds (5 minutes).
pub const MAX_ATTESTATION_AGE_MS: u64 = 300_000;
/// Maximum byte length of raw hardware attestation evidence payload.
pub const MAX_ATTESTATION_PAYLOAD_BYTES: u64 = 16_384;
/// Maximum number of optional secondary approvers enrolled alongside the 4 primary slots.
pub const MAX_SECONDARY_APPROVERS: u64 = 8;
/// Canonical schema tag for [`FrostRootQuorumReceipt`].
pub const FROST_ROOT_QUORUM_RECEIPT_SCHEMA: &str = "aspen.vault.frost-root-quorum-receipt.v1";
/// Canonical schema tag for [`DomainThresholdKekReceipt`].
pub const DOMAIN_THRESHOLD_KEK_RECEIPT_SCHEMA: &str = "aspen.vault.domain-threshold-kek-receipt.v1";

const FROST_QUORUM_RECEIPT_DOMAIN: &[u8] = b"aspen.vault.frost-root-quorum-receipt.v1\0";
const DOMAIN_KEK_RECEIPT_DOMAIN: &[u8] = b"aspen.vault.domain-threshold-kek-receipt.v1\0";
const ATTESTATION_WITNESS_DOMAIN: &[u8] = b"aspen.vault.verified-hw-attestation.v1\0";

/// Explicit non-claims for FROST root custody verification in `#![no_std]` `molten-vault-core`.
#[derive(
    Clone,
    Copy,
    Debug,
    Eq,
    PartialEq,
    Ord,
    PartialOrd,
    Hash,
    serde::Serialize,
    serde::Deserialize
)]
#[serde(rename_all = "kebab-case")]
pub enum FrostCryptoNonClaim {
    NoInCrateSchnorrFrostArithmetic,
    RequiresAdmittedFrostSignerPortForGroupSignatures,
    RequiresHardwareBackedAttestationPortForInteractiveDomains,
    ShamirGf256KekReconstructionIsNative,
}

/// Complete non-claim set attached to [`FrostRootQuorumReceipt`].
pub const FROST_CRYPTO_NON_CLAIMS: [FrostCryptoNonClaim; 4] = [
    FrostCryptoNonClaim::NoInCrateSchnorrFrostArithmetic,
    FrostCryptoNonClaim::RequiresAdmittedFrostSignerPortForGroupSignatures,
    FrostCryptoNonClaim::RequiresHardwareBackedAttestationPortForInteractiveDomains,
    FrostCryptoNonClaim::ShamirGf256KekReconstructionIsNative,
];

/// Four independent hardware/physical root custody domains plus optional secondary mobile approver.
///
/// Primary pocket anchor is ALWAYS Shard `1` ([`Self::IphoneSecureEnclaveFaceId`]).
#[derive(
    Clone,
    Copy,
    Debug,
    Eq,
    PartialEq,
    Ord,
    PartialOrd,
    Hash,
    serde::Serialize,
    serde::Deserialize
)]
#[serde(rename_all = "kebab-case")]
pub enum CustodyDomainSlot {
    /// Shard 1: Primary pocket approver (iPhone Apple Secure Enclave + Face ID via
    /// `onix-darwin` / `onix-mesh-ffi`).
    IphoneSecureEnclaveFaceId,
    /// Shard 2: Workstation enclave (Mac Pro Apple Silicon Secure Enclave).
    MacProAppleSiliconSecureEnclave,
    /// Shard 3: Removable hardware token (physical FIDO2 / YubiKey PIV).
    PhysicalFido2YubiKey,
    /// Shard 4: Air-gapped physical backup (offline metal / paper recovery shard).
    OfflineMetalPaperRecoveryShard,
    /// Optional secondary mobile approver (Android / Pixel Fold StrongBox via
    /// `OnixResearch/rex-android`). Never displaces Shard 1 as primary pocket anchor.
    AndroidStrongBoxSecondary,
}

impl CustodyDomainSlot {
    /// Canonical `1..=4` Shamir shard index for primary root custody slots, or `None` for the
    /// optional secondary approver.
    #[must_use]
    pub const fn primary_shard_index(self) -> Option<u8> {
        match self {
            Self::IphoneSecureEnclaveFaceId => Some(1),
            Self::MacProAppleSiliconSecureEnclave => Some(2),
            Self::PhysicalFido2YubiKey => Some(3),
            Self::OfflineMetalPaperRecoveryShard => Some(4),
            Self::AndroidStrongBoxSecondary => None,
        }
    }

    /// True only for Shard 1 (iPhone Apple Secure Enclave + Face ID).
    #[must_use]
    pub const fn is_primary_pocket_anchor(self) -> bool {
        matches!(self, Self::IphoneSecureEnclaveFaceId)
    }

    /// True for interactive hardware slots that require verified hardware attestation on online
    /// root actions (offline metal/paper shard requires physical presentation, not an online
    /// enclave).
    #[must_use]
    pub const fn requires_hardware_attestation(self) -> bool {
        match self {
            Self::IphoneSecureEnclaveFaceId
            | Self::MacProAppleSiliconSecureEnclave
            | Self::PhysicalFido2YubiKey
            | Self::AndroidStrongBoxSecondary => true,
            Self::OfflineMetalPaperRecoveryShard => false,
        }
    }

    /// Canonical identifier string for receipts and logs.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::IphoneSecureEnclaveFaceId => "iphone-secure-enclave-faceid",
            Self::MacProAppleSiliconSecureEnclave => "mac-pro-apple-silicon-secure-enclave",
            Self::PhysicalFido2YubiKey => "physical-fido2-yubikey",
            Self::OfflineMetalPaperRecoveryShard => "offline-metal-paper-recovery-shard",
            Self::AndroidStrongBoxSecondary => "android-strongbox-secondary",
        }
    }

    /// Canonical ordered list of the four primary `2-of-4` root custody slots.
    #[must_use]
    pub const fn primary_four() -> [Self; 4] {
        [
            Self::IphoneSecureEnclaveFaceId,
            Self::MacProAppleSiliconSecureEnclave,
            Self::PhysicalFido2YubiKey,
            Self::OfflineMetalPaperRecoveryShard,
        ]
    }
}

/// Admitted hardware attestation roots for ephemeral `<= 15m` Aspen Capability leases.
#[derive(
    Clone,
    Copy,
    Debug,
    Eq,
    PartialEq,
    Ord,
    PartialOrd,
    Hash,
    serde::Serialize,
    serde::Deserialize
)]
#[serde(rename_all = "kebab-case")]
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

/// Untrusted hardware attestation evidence presented by a caller before cryptographic verification.
///
/// Intentionally carries ZERO self-asserted `is_verified` boolean; admission requires verifying
/// this evidence through [`HardwareAttestationVerifierPort`] to obtain a non-constructible
/// [`VerifiedHardwareAttestation`] witness.
#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HardwareAttestationEvidence {
    pub root_kind: HardwareAttestationRootKind,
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
    root_kind: HardwareAttestationRootKind,
    cohort_ref: alloc::string::String,
    request_digest_blake3: alloc::string::String,
    attestation_digest_blake3: alloc::string::String,
    attested_at_ms: u64,
}

impl VerifiedHardwareAttestation {
    #[must_use]
    pub const fn root_kind(&self) -> HardwareAttestationRootKind {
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
    crate::identity::validate_slug("attestation.cohort_ref", &evidence.cohort_ref)?;
    let _ = crate::identity::encoding::decode_lower_hex_32(
        &evidence.request_digest_blake3,
        "attestation.request_digest_blake3",
    )?;
    if evidence.attestation_payload_bytes.is_empty()
        || (evidence.attestation_payload_bytes.len() as u64) > MAX_ATTESTATION_PAYLOAD_BYTES
    {
        return Err(crate::identity::SecretError::Unauthorized(alloc::string::String::from(
            "hardware attestation payload length is out of bounds",
        )));
    }
    if !crate::identity::encoding::ct_eq_str(&evidence.request_digest_blake3, expected_request_digest_hex) {
        return Err(crate::identity::SecretError::Unauthorized(alloc::string::String::from(
            "hardware attestation request digest does not match request",
        )));
    }
    if evidence.attested_at_ms > now_ms {
        return Err(crate::identity::SecretError::Unauthorized(alloc::string::String::from(
            "hardware attestation timestamp lies in the future",
        )));
    }
    if now_ms.saturating_sub(evidence.attested_at_ms) > MAX_ATTESTATION_AGE_MS {
        return Err(crate::identity::SecretError::Unauthorized(alloc::string::String::from(
            "hardware attestation evidence has expired beyond freshness bound",
        )));
    }

    verifier.verify_hardware_evidence(evidence, expected_request_digest_hex)?;

    let mut hasher = blake3::Hasher::new();
    hasher.update(ATTESTATION_WITNESS_DOMAIN);
    hasher.update(evidence.root_kind.as_str().as_bytes());
    hasher.update(evidence.cohort_ref.as_bytes());
    hasher.update(evidence.request_digest_blake3.as_bytes());
    hasher.update(&evidence.attested_at_ms.to_le_bytes());
    hasher.update(&evidence.attestation_payload_bytes);
    let attestation_digest_blake3 = alloc::string::String::from(hasher.finalize().to_hex().as_str());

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
pub struct EphemeralVaultLeaseRequest {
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
pub fn validate_ephemeral_vault_lease_request(
    request: &EphemeralVaultLeaseRequest,
    attestation_verifier: &dyn HardwareAttestationVerifierPort,
) -> core::result::Result<VerifiedHardwareAttestation, crate::identity::SecretError> {
    crate::identity::validate_slug("lease.principal", &request.principal)?;
    if request.is_standing_credential {
        return Err(crate::identity::SecretError::Unauthorized(alloc::string::String::from(
            "standing credentials are forbidden under zero-trust ephemeral lease policy",
        )));
    }
    if request.requested_ttl_secs == 0 || request.requested_ttl_secs > MAX_EPHEMERAL_LEASE_TTL_SECS {
        return Err(crate::identity::SecretError::Unauthorized(alloc::format!(
            "ephemeral capability lease TTL {}s exceeds hard <= {}s (15m) ceiling",
            request.requested_ttl_secs,
            MAX_EPHEMERAL_LEASE_TTL_SECS
        )));
    }
    let Some(attestation) = &request.hardware_attestation else {
        return Err(crate::identity::SecretError::Unauthorized(alloc::string::String::from(
            "ephemeral capability lease requires verifiable hardware attestation evidence",
        )));
    };
    verify_hardware_attestation(attestation_verifier, attestation, &request.request_digest_blake3, request.now_ms)
}

/// One Shamir GF(256) [`crate::threshold::KekShare`] explicitly bound to a hardware/physical
/// [`CustodyDomainSlot`].
///
/// Zeroizes share payload bytes on drop and redacts payload in `Debug`.
#[derive(
    Clone,
    Eq,
    PartialEq,
    zeroize::Zeroize,
    zeroize::ZeroizeOnDrop,
    serde::Serialize,
    serde::Deserialize
)]
#[serde(deny_unknown_fields)]
pub struct DomainAssignedKekShare {
    #[zeroize(skip)]
    pub domain_slot: CustodyDomainSlot,
    pub share: crate::threshold::KekShare,
}

impl core::fmt::Debug for DomainAssignedKekShare {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("DomainAssignedKekShare")
            .field("domain_slot", &self.domain_slot)
            .field("share", &self.share)
            .finish()
    }
}

/// Optional secondary mobile approver enrollment (e.g., Android / Pixel Fold StrongBox).
#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SecondaryApproverEnrollment {
    pub approver_id: alloc::string::String,
    pub root_kind: HardwareAttestationRootKind,
    pub key_commitment_blake3: alloc::string::String,
}

/// Canonical `2-of-4` hardware/physical root custody policy anchored on iPhone Apple Secure
/// Enclave + Face ID (Shard 1).
#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RootCustodyDomainPolicy {
    pub threshold_k: u8,
    pub total_n: u8,
    pub group_commitment_blake3: alloc::string::String,
    pub primary_pocket_anchor: CustodyDomainSlot,
    pub enrolled_primary_slots: alloc::vec::Vec<CustodyDomainSlot>,
    pub secondary_approvers: alloc::vec::Vec<SecondaryApproverEnrollment>,
}

impl RootCustodyDomainPolicy {
    /// Construct the canonical `2-of-4` root custody policy anchored on iPhone Secure Enclave +
    /// Face ID (Shard 1), Mac Pro Apple Silicon Secure Enclave (Shard 2), physical FIDO2/YubiKey
    /// (Shard 3), and offline metal/paper recovery shard (Shard 4).
    ///
    /// # Errors
    /// Returns [`crate::identity::SecretError::Validation`] if `group_commitment_blake3` is
    /// invalid.
    pub fn canonical_two_of_four(
        group_commitment_blake3: alloc::string::String,
        secondary_approvers: alloc::vec::Vec<SecondaryApproverEnrollment>,
    ) -> core::result::Result<Self, crate::identity::SecretError> {
        let policy = Self {
            threshold_k: ROOT_CUSTODY_THRESHOLD_K,
            total_n: ROOT_CUSTODY_TOTAL_N,
            group_commitment_blake3,
            primary_pocket_anchor: CustodyDomainSlot::IphoneSecureEnclaveFaceId,
            enrolled_primary_slots: CustodyDomainSlot::primary_four().to_vec(),
            secondary_approvers,
        };
        policy.validate()?;
        Ok(policy)
    }

    /// Validate that `2-of-4` custody invariants hold and Shard 1 remains iPhone Apple Secure
    /// Enclave + Face ID.
    ///
    /// # Errors
    /// Returns [`crate::identity::SecretError::Validation`] on any policy invariant violation.
    // r[impl molten.authority.threshold_root_and_break_glass_recovery]
    pub fn validate(&self) -> core::result::Result<(), crate::identity::SecretError> {
        if self.threshold_k != ROOT_CUSTODY_THRESHOLD_K || self.total_n != ROOT_CUSTODY_TOTAL_N {
            return Err(crate::identity::SecretError::validation(
                "root custody policy must enforce exact 2-of-4 threshold parameters",
            ));
        }
        let _ = crate::identity::encoding::decode_lower_hex_32(
            &self.group_commitment_blake3,
            "root_custody.group_commitment_blake3",
        )?;
        if !self.primary_pocket_anchor.is_primary_pocket_anchor() {
            return Err(crate::identity::SecretError::validation(
                "primary pocket anchor must remain iPhone Apple Secure Enclave + Face ID (Shard 1)",
            ));
        }
        if self.enrolled_primary_slots != CustodyDomainSlot::primary_four() {
            return Err(crate::identity::SecretError::validation(
                "enrolled primary slots must match canonical 4 hardware/physical custody domains",
            ));
        }
        if (self.secondary_approvers.len() as u64) > MAX_SECONDARY_APPROVERS {
            return Err(crate::identity::SecretError::validation("too many secondary approvers enrolled"));
        }
        let mut seen_ids = alloc::collections::BTreeSet::new();
        for secondary in &self.secondary_approvers {
            crate::identity::validate_slug("secondary_approver.id", &secondary.approver_id)?;
            if !seen_ids.insert(secondary.approver_id.as_str()) {
                return Err(crate::identity::SecretError::validation("duplicate secondary approver id"));
            }
            let _ = crate::identity::encoding::decode_lower_hex_32(
                &secondary.key_commitment_blake3,
                "secondary_approver.key_commitment_blake3",
            )?;
        }
        Ok(())
    }
}

/// Non-secret receipt emitted after reconstructing a Cluster KEK from `>= 2` distinct hardware /
/// physical custody domains via [`crate::threshold::combine_cluster_kek`].
#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DomainThresholdKekReceipt {
    pub schema: alloc::string::String,
    pub participating_slots: alloc::vec::Vec<CustodyDomainSlot>,
    pub participating_indices: alloc::vec::Vec<u8>,
    pub kek_commitment_blake3: alloc::string::String,
    pub reconstructed_at_ms: u64,
    pub receipt_ref: alloc::string::String,
}

/// Split a 32-byte Cluster KEK into 4 domain-assigned Shamir GF(256) shares (threshold `k = 2`)
/// directly reusing [`crate::threshold::split_kek`].
///
/// # Errors
/// Returns [`crate::threshold::ThresholdError`] if entropy is insufficient or splitting fails.
// r[impl molten.authority.threshold_root_and_break_glass_recovery]
pub fn split_root_kek_two_of_four(
    kek: &crate::policy::ClusterKek,
    entropy: &[u8],
) -> core::result::Result<alloc::vec::Vec<DomainAssignedKekShare>, crate::threshold::ThresholdError> {
    let raw_shares =
        crate::threshold::split_kek(kek.as_bytes(), ROOT_CUSTODY_THRESHOLD_K, ROOT_CUSTODY_TOTAL_N, entropy)?;
    let slots = CustodyDomainSlot::primary_four();
    let mut assigned = alloc::vec::Vec::with_capacity(slots.len());
    for (slot, share) in slots.into_iter().zip(raw_shares) {
        assigned.push(DomainAssignedKekShare {
            domain_slot: slot,
            share,
        });
    }
    Ok(assigned)
}

/// Reconstruct the Cluster KEK from `>= 2` distinct domain-assigned Shamir shares, strictly
/// reusing [`crate::threshold::combine_cluster_kek`] and verifying BLAKE3 commitment binding.
///
/// Fails closed on `< 2` shares, duplicate slots, duplicate share indices, mismatched slot-index
/// bindings, tampered shares, or commitment mismatch, zeroizing all intermediate buffers.
///
/// # Errors
/// Returns [`crate::identity::SecretError`] on any quorum, domain, or cryptographic failure.
// r[impl molten.authority.threshold_root_and_break_glass_recovery]
pub fn reconstruct_root_kek_two_of_four(
    expected_commitment_hex: &str,
    shares: &[DomainAssignedKekShare],
    now_ms: u64,
) -> core::result::Result<(crate::policy::ClusterKek, DomainThresholdKekReceipt), crate::identity::SecretError> {
    let expected_commitment =
        crate::identity::encoding::decode_lower_hex_32(expected_commitment_hex, "expected_kek_commitment_blake3")?;
    if shares.len() < usize::from(ROOT_CUSTODY_THRESHOLD_K) {
        return Err(crate::identity::SecretError::Unauthorized(alloc::format!(
            "2-of-4 threshold KEK reconstruction requires at least {} distinct shares, got {}",
            ROOT_CUSTODY_THRESHOLD_K,
            shares.len()
        )));
    }

    let mut seen_slots = alloc::collections::BTreeSet::new();
    let mut raw_shares = alloc::vec::Vec::with_capacity(shares.len());
    let mut participating_slots = alloc::vec::Vec::with_capacity(shares.len());
    let mut participating_indices = alloc::vec::Vec::with_capacity(shares.len());

    for item in shares {
        let Some(expected_index) = item.domain_slot.primary_shard_index() else {
            return Err(crate::identity::SecretError::Unauthorized(alloc::string::String::from(
                "secondary approver slot cannot substitute for a primary 2-of-4 KEK shard",
            )));
        };
        if item.share.index != expected_index
            || item.share.threshold_k != ROOT_CUSTODY_THRESHOLD_K
            || item.share.total_n != ROOT_CUSTODY_TOTAL_N
        {
            return Err(crate::identity::SecretError::Unauthorized(alloc::format!(
                "share index {} does not match custody domain {} (expected shard {})",
                item.share.index,
                item.domain_slot.as_str(),
                expected_index
            )));
        }
        if !seen_slots.insert(item.domain_slot) {
            return Err(crate::identity::SecretError::Unauthorized(alloc::format!(
                "duplicate custody domain slot `{}` in 2-of-4 KEK reconstruction",
                item.domain_slot.as_str()
            )));
        }
        raw_shares.push(item.share.clone());
        participating_slots.push(item.domain_slot);
        participating_indices.push(item.share.index);
    }

    let kek = crate::threshold::combine_cluster_kek(&raw_shares).map_err(|err| {
        crate::identity::SecretError::Crypto(alloc::format!("2-of-4 KEK reconstruction failed: {err}"))
    })?;
    drop(raw_shares);

    let actual_commitment = crate::threshold::compute_kek_commitment(kek.as_bytes());
    if !crate::identity::encoding::ct_eq_bytes(&actual_commitment, &expected_commitment) {
        return Err(crate::identity::SecretError::Unauthorized(alloc::string::String::from(
            "reconstructed Cluster KEK does not match expected root commitment",
        )));
    }

    let kek_commitment_blake3 = crate::identity::encoding::encode_lower_hex(&actual_commitment);
    let receipt_ref =
        compute_domain_kek_receipt_ref(&participating_slots, &participating_indices, &kek_commitment_blake3, now_ms);
    let receipt = DomainThresholdKekReceipt {
        schema: alloc::string::String::from(DOMAIN_THRESHOLD_KEK_RECEIPT_SCHEMA),
        participating_slots,
        participating_indices,
        kek_commitment_blake3,
        reconstructed_at_ms: now_ms,
        receipt_ref,
    };
    Ok((kek, receipt))
}

/// Root authority action classes requiring `2-of-4` FROST threshold quorum authorization.
#[derive(
    Clone,
    Copy,
    Debug,
    Eq,
    PartialEq,
    Ord,
    PartialOrd,
    Hash,
    serde::Serialize,
    serde::Deserialize
)]
#[serde(rename_all = "kebab-case")]
pub enum FrostRootActionKind {
    RootPolicyRotation,
    TrustAnchorAdmission,
    EmergencyRootKeyReissuance,
    ClusterKekRotation,
    EnforceRollbackToAudit,
}

impl FrostRootActionKind {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::RootPolicyRotation => "root-policy-rotation",
            Self::TrustAnchorAdmission => "trust-anchor-admission",
            Self::EmergencyRootKeyReissuance => "emergency-root-key-reissuance",
            Self::ClusterKekRotation => "cluster-kek-rotation",
            Self::EnforceRollbackToAudit => "enforce-rollback-to-audit",
        }
    }
}

/// One hardware/physical custody domain's FROST partial signature submission.
///
/// Zeroizes raw partial signature bytes on drop and redacts them in `Debug`.
#[derive(Clone, Eq, PartialEq, zeroize::Zeroize, zeroize::ZeroizeOnDrop)]
pub struct FrostPartialSignatureSubmission {
    #[zeroize(skip)]
    pub domain_slot: CustodyDomainSlot,
    pub shard_index: u8,
    pub group_commitment_blake3: alloc::string::String,
    pub action_digest_blake3: alloc::string::String,
    pub partial_signature_bytes: alloc::vec::Vec<u8>,
    #[zeroize(skip)]
    pub hardware_attestation: Option<HardwareAttestationEvidence>,
}

impl core::fmt::Debug for FrostPartialSignatureSubmission {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("FrostPartialSignatureSubmission")
            .field("domain_slot", &self.domain_slot)
            .field("shard_index", &self.shard_index)
            .field("group_commitment_blake3", &self.group_commitment_blake3)
            .field("action_digest_blake3", &self.action_digest_blake3)
            .field("partial_signature_bytes", &"[REDACTED]")
            .field("has_hardware_attestation", &self.hardware_attestation.is_some())
            .finish()
    }
}

/// Cryptographic verification port for externally produced FROST `2-of-4` partial and aggregated
/// signatures.
pub trait FrostSignatureVerifierPort {
    /// Verify that all supplied partial signatures belong to `group_commitment_blake3`, sign
    /// `action_digest_blake3`, and aggregate to a valid FROST group signature digest.
    ///
    /// # Errors
    /// Returns [`crate::identity::SecretError::Unauthorized`] on any cryptographic failure.
    fn verify_and_aggregate(
        &self,
        group_commitment_blake3: &str,
        action_digest_blake3: &str,
        submissions: &[FrostPartialSignatureSubmission],
    ) -> core::result::Result<alloc::string::String, crate::identity::SecretError>;
}

/// Ports required by [`verify_frost_root_quorum`].
pub struct FrostQuorumVerifierPorts<'a> {
    pub frost_verifier: &'a dyn FrostSignatureVerifierPort,
    pub attestation_verifier: &'a dyn HardwareAttestationVerifierPort,
}

/// Request evaluated by [`verify_frost_root_quorum`].
pub struct FrostRootQuorumRequest<'a> {
    pub action_kind: FrostRootActionKind,
    pub action_digest_blake3: &'a str,
    pub submissions: &'a [FrostPartialSignatureSubmission],
    pub now_ms: u64,
}

/// Canonical non-secret receipt emitted when a `2-of-4` FROST root authority action succeeds.
#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FrostRootQuorumReceipt {
    pub schema: alloc::string::String,
    pub action_kind: FrostRootActionKind,
    pub action_digest_blake3: alloc::string::String,
    pub group_commitment_blake3: alloc::string::String,
    pub participating_slots: alloc::vec::Vec<CustodyDomainSlot>,
    pub participating_indices: alloc::vec::Vec<u8>,
    pub aggregated_signature_digest_blake3: alloc::string::String,
    pub authorized_at_ms: u64,
    pub non_claims: alloc::vec::Vec<FrostCryptoNonClaim>,
    pub receipt_ref: alloc::string::String,
}

/// Verify a `2-of-4` FROST root-authority quorum fail-closed in `#![no_std]`.
///
/// Rejects `< 2` shares, duplicate shard indices, duplicate domain slots, unattested or
/// unverified interactive hardware slots, mismatched group/action digests, or failed FROST
/// cryptographic verification.
///
/// # Errors
/// Returns [`crate::identity::SecretError`] on any policy, quorum, attestation, or signature
/// failure.
// r[impl molten.authority.threshold_root_and_break_glass_recovery]
pub fn verify_frost_root_quorum(
    policy: &RootCustodyDomainPolicy,
    ports: &FrostQuorumVerifierPorts<'_>,
    request: &FrostRootQuorumRequest<'_>,
) -> core::result::Result<FrostRootQuorumReceipt, crate::identity::SecretError> {
    policy.validate()?;
    let _ = crate::identity::encoding::decode_lower_hex_32(request.action_digest_blake3, "frost.action_digest_blake3")?;

    if request.submissions.len() < usize::from(policy.threshold_k) {
        return Err(crate::identity::SecretError::Unauthorized(alloc::format!(
            "2-of-4 FROST root action requires at least {} distinct custody shares, got {}",
            policy.threshold_k,
            request.submissions.len()
        )));
    }

    let mut seen_slots = alloc::collections::BTreeSet::new();
    let mut seen_indices = alloc::collections::BTreeSet::new();
    let mut participating_slots = alloc::vec::Vec::with_capacity(request.submissions.len());
    let mut participating_indices = alloc::vec::Vec::with_capacity(request.submissions.len());

    for sub in request.submissions {
        validate_frost_submission(
            policy,
            ports.attestation_verifier,
            sub,
            request.action_digest_blake3,
            request.now_ms,
        )?;
        if !seen_slots.insert(sub.domain_slot) {
            return Err(crate::identity::SecretError::Unauthorized(alloc::format!(
                "duplicate custody domain `{}` in FROST quorum",
                sub.domain_slot.as_str()
            )));
        }
        if !seen_indices.insert(sub.shard_index) {
            return Err(crate::identity::SecretError::Unauthorized(alloc::format!(
                "duplicate shard index {} in FROST quorum",
                sub.shard_index
            )));
        }
        participating_slots.push(sub.domain_slot);
        participating_indices.push(sub.shard_index);
    }

    let aggregated_signature_digest_blake3 = ports.frost_verifier.verify_and_aggregate(
        &policy.group_commitment_blake3,
        request.action_digest_blake3,
        request.submissions,
    )?;
    let _ = crate::identity::encoding::decode_lower_hex_32(
        &aggregated_signature_digest_blake3,
        "frost.aggregated_signature_digest_blake3",
    )?;

    let receipt_ref = compute_frost_quorum_receipt_ref(&FrostReceiptDigestInput {
        action_kind: request.action_kind,
        action_digest: request.action_digest_blake3,
        group_commitment: &policy.group_commitment_blake3,
        slots: &participating_slots,
        agg_sig_digest: &aggregated_signature_digest_blake3,
        now_ms: request.now_ms,
    });
    Ok(FrostRootQuorumReceipt {
        schema: alloc::string::String::from(FROST_ROOT_QUORUM_RECEIPT_SCHEMA),
        action_kind: request.action_kind,
        action_digest_blake3: alloc::string::String::from(request.action_digest_blake3),
        group_commitment_blake3: policy.group_commitment_blake3.clone(),
        participating_slots,
        participating_indices,
        aggregated_signature_digest_blake3,
        authorized_at_ms: request.now_ms,
        non_claims: FROST_CRYPTO_NON_CLAIMS.to_vec(),
        receipt_ref,
    })
}

fn validate_frost_submission(
    policy: &RootCustodyDomainPolicy,
    attestation_verifier: &dyn HardwareAttestationVerifierPort,
    sub: &FrostPartialSignatureSubmission,
    expected_action_digest: &str,
    now_ms: u64,
) -> core::result::Result<(), crate::identity::SecretError> {
    let Some(expected_index) = sub.domain_slot.primary_shard_index() else {
        return Err(crate::identity::SecretError::Unauthorized(alloc::string::String::from(
            "secondary approver cannot substitute for a primary 2-of-4 FROST root custody shard",
        )));
    };
    if sub.shard_index != expected_index {
        return Err(crate::identity::SecretError::Unauthorized(alloc::format!(
            "FROST shard index {} does not match domain {} (expected {})",
            sub.shard_index,
            sub.domain_slot.as_str(),
            expected_index
        )));
    }
    if !crate::identity::encoding::ct_eq_str(&sub.group_commitment_blake3, &policy.group_commitment_blake3) {
        return Err(crate::identity::SecretError::Unauthorized(alloc::string::String::from(
            "FROST share group commitment mismatch",
        )));
    }
    if !crate::identity::encoding::ct_eq_str(&sub.action_digest_blake3, expected_action_digest) {
        return Err(crate::identity::SecretError::Unauthorized(alloc::string::String::from(
            "FROST share action digest mismatch",
        )));
    }
    if sub.partial_signature_bytes.is_empty() {
        return Err(crate::identity::SecretError::Unauthorized(alloc::string::String::from(
            "FROST partial signature payload must not be empty",
        )));
    }
    if sub.domain_slot.requires_hardware_attestation() {
        let Some(att) = &sub.hardware_attestation else {
            return Err(crate::identity::SecretError::Unauthorized(alloc::format!(
                "interactive custody domain `{}` requires fresh hardware attestation",
                sub.domain_slot.as_str()
            )));
        };
        let verified = verify_hardware_attestation(attestation_verifier, att, expected_action_digest, now_ms)?;
        if !domain_matches_attestation_root(sub.domain_slot, verified.root_kind()) {
            return Err(crate::identity::SecretError::Unauthorized(alloc::format!(
                "hardware attestation root `{}` does not match custody domain `{}`",
                verified.root_kind().as_str(),
                sub.domain_slot.as_str()
            )));
        }
    }
    Ok(())
}

const fn domain_matches_attestation_root(slot: CustodyDomainSlot, root: HardwareAttestationRootKind) -> bool {
    matches!(
        (slot, root),
        (CustodyDomainSlot::IphoneSecureEnclaveFaceId, HardwareAttestationRootKind::IphoneSecureEnclaveFaceId)
            | (
                CustodyDomainSlot::MacProAppleSiliconSecureEnclave,
                HardwareAttestationRootKind::MacProAppleSiliconSecureEnclave
            )
            | (CustodyDomainSlot::PhysicalFido2YubiKey, HardwareAttestationRootKind::PhysicalFido2YubiKeyPiv)
            | (
                CustodyDomainSlot::AndroidStrongBoxSecondary,
                HardwareAttestationRootKind::AndroidPixelFoldStrongBoxSecondary
            )
    )
}

fn compute_domain_kek_receipt_ref(
    slots: &[CustodyDomainSlot],
    indices: &[u8],
    commitment_hex: &str,
    now_ms: u64,
) -> alloc::string::String {
    let mut hasher = blake3::Hasher::new();
    hasher.update(DOMAIN_KEK_RECEIPT_DOMAIN);
    hasher.update(&now_ms.to_le_bytes());
    hasher.update(commitment_hex.as_bytes());
    for (slot, &idx) in slots.iter().zip(indices.iter()) {
        hasher.update(slot.as_str().as_bytes());
        hasher.update(&[idx]);
    }
    alloc::format!("blake3:{}", hasher.finalize().to_hex())
}

struct FrostReceiptDigestInput<'a> {
    action_kind: FrostRootActionKind,
    action_digest: &'a str,
    group_commitment: &'a str,
    slots: &'a [CustodyDomainSlot],
    agg_sig_digest: &'a str,
    now_ms: u64,
}

fn compute_frost_quorum_receipt_ref(input: &FrostReceiptDigestInput<'_>) -> alloc::string::String {
    let mut hasher = blake3::Hasher::new();
    hasher.update(FROST_QUORUM_RECEIPT_DOMAIN);
    hasher.update(input.action_kind.as_str().as_bytes());
    hasher.update(input.action_digest.as_bytes());
    hasher.update(input.group_commitment.as_bytes());
    hasher.update(input.agg_sig_digest.as_bytes());
    hasher.update(&input.now_ms.to_le_bytes());
    for slot in input.slots {
        hasher.update(slot.as_str().as_bytes());
    }
    alloc::format!("blake3:{}", hasher.finalize().to_hex())
}
