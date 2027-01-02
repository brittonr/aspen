//! Hardware/physical root custody domain types and `2-of-4` policy validation.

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

/// Complete non-claim set attached to [`super::FrostRootQuorumReceipt`].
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
#[octet::sealed_enum]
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
            threshold_k: super::ROOT_CUSTODY_THRESHOLD_K,
            total_n: super::ROOT_CUSTODY_TOTAL_N,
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
        if self.threshold_k != super::ROOT_CUSTODY_THRESHOLD_K || self.total_n != super::ROOT_CUSTODY_TOTAL_N {
            return Err(crate::identity::SecretError::validation(
                "root custody policy must enforce exact 2-of-4 threshold parameters",
            ));
        }
        let _ = crate::identity::encoding::decode_lower_hex_32(
            &self.group_commitment_blake3,
            crate::identity::FieldName("root_custody.group_commitment_blake3"),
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
        if (self.secondary_approvers.len() as u64) > super::MAX_SECONDARY_APPROVERS {
            return Err(crate::identity::SecretError::validation("too many secondary approvers enrolled"));
        }
        let mut seen_ids = alloc::collections::BTreeSet::new();
        for secondary in &self.secondary_approvers {
            crate::identity::validate_slug(
                crate::identity::FieldName("secondary_approver.id"),
                &secondary.approver_id,
            )?;
            if !seen_ids.insert(secondary.approver_id.as_str()) {
                return Err(crate::identity::SecretError::validation("duplicate secondary approver id"));
            }
            let _ = crate::identity::encoding::decode_lower_hex_32(
                &secondary.key_commitment_blake3,
                crate::identity::FieldName("secondary_approver.key_commitment_blake3"),
            )?;
        }
        debug_assert_eq!(self.threshold_k, super::ROOT_CUSTODY_THRESHOLD_K);
        debug_assert_eq!(seen_ids.len(), self.secondary_approvers.len());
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
