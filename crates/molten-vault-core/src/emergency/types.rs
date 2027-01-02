//! Core value types for Break-Glass Local Recovery.

/// Explicit FSM phase of [`super::BreakGlassLocalRecoveryMachine`].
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
pub enum BreakGlassRecoveryPhase {
    Idle,
    Verified,
    CapabilityMinted,
    Denied,
}

/// Strictly bounded local recovery capability scopes.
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
pub enum BreakGlassRecoveryScope {
    Unseal,
    Repair,
    ReEnroll,
}

impl BreakGlassRecoveryScope {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Unseal => "unseal",
            Self::Repair => "repair",
            Self::ReEnroll => "re-enroll",
        }
    }
}

/// Public-key-only physical hardware recovery key entry enrolled in [`SealedLocalRecoveryAnchor`].
///
/// Stores ONLY the asymmetric public key (never a symmetric secret or MAC key), so reading the
/// persisted anchor file gives an attacker ZERO ability to forge console assertions or mint
/// recovery capabilities.
#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AdmittedHardwareRecoveryKey {
    pub key_id: alloc::string::String,
    pub root_kind: crate::frost_custody::HardwareAttestationRootKind,
    pub public_key_hex: alloc::string::String,
}

impl AdmittedHardwareRecoveryKey {
    /// Validate key metadata and public key material.
    ///
    /// # Errors
    /// Returns [`crate::identity::SecretError::Validation`] on malformed fields or non-hardware
    /// root.
    pub fn validate(&self) -> core::result::Result<[u8; 32], crate::identity::SecretError> {
        crate::identity::validate_slug(crate::identity::FieldName("hardware_key.key_id"), &self.key_id)?;
        match self.root_kind {
            crate::frost_custody::HardwareAttestationRootKind::PhysicalFido2YubiKeyPiv
            | crate::frost_custody::HardwareAttestationRootKind::Tpm2UkiSiliconToCommit => {}
            crate::frost_custody::HardwareAttestationRootKind::IphoneSecureEnclaveFaceId
            | crate::frost_custody::HardwareAttestationRootKind::MacProAppleSiliconSecureEnclave
            | crate::frost_custody::HardwareAttestationRootKind::AndroidPixelFoldStrongBoxSecondary => {
                return Err(crate::identity::SecretError::validation(
                    "console hardware recovery key must be physical FIDO2/YubiKey or TPM2/UKI",
                ));
            }
        }
        let bytes = crate::identity::encoding::decode_lower_hex_32(
            &self.public_key_hex,
            crate::identity::FieldName("hardware_key.public_key_hex"),
        )?;
        if bytes.iter().all(|&b| b == 0) {
            return Err(crate::identity::SecretError::validation("hardware recovery public key must not be all-zero"));
        }
        debug_assert!(!bytes.iter().all(|&b| b == 0));
        debug_assert!(!self.key_id.is_empty());
        Ok(bytes)
    }
}

/// Locally sealed recovery anchor persisted on disk/TPM (zero network, zero Raft, zero symmetric
/// secret material).
#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SealedLocalRecoveryAnchor {
    pub schema: alloc::string::String,
    pub node_id: alloc::string::String,
    pub generation: u64,
    pub kek_commitment_blake3: alloc::string::String,
    pub admitted_hardware_keys: alloc::vec::Vec<AdmittedHardwareRecoveryKey>,
}

impl SealedLocalRecoveryAnchor {
    /// Validate structural invariants of the locally sealed anchor.
    ///
    /// # Errors
    /// Returns [`crate::identity::SecretError::Validation`] on malformed fields.
    pub fn validate(&self) -> core::result::Result<(), crate::identity::SecretError> {
        if self.schema != super::SEALED_LOCAL_RECOVERY_ANCHOR_SCHEMA {
            return Err(crate::identity::SecretError::validation("unsupported local recovery anchor schema"));
        }
        crate::identity::validate_slug(crate::identity::FieldName("anchor.node_id"), &self.node_id)?;
        if self.generation == 0 {
            return Err(crate::identity::SecretError::validation("anchor.generation must be >= 1"));
        }
        let _ = crate::identity::encoding::decode_lower_hex_32(
            &self.kek_commitment_blake3,
            crate::identity::FieldName("anchor.kek_commitment_blake3"),
        )?;
        if (self.admitted_hardware_keys.len() as u64) > super::MAX_ADMITTED_HARDWARE_RECOVERY_KEYS {
            return Err(crate::identity::SecretError::validation("too many admitted hardware recovery keys"));
        }
        let mut seen = alloc::collections::BTreeSet::new();
        for key in &self.admitted_hardware_keys {
            let _ = key.validate()?;
            if !seen.insert(key.key_id.as_str()) {
                return Err(crate::identity::SecretError::validation("duplicate hardware recovery key_id"));
            }
        }
        debug_assert!(self.generation >= 1);
        debug_assert_eq!(seen.len(), self.admitted_hardware_keys.len());
        Ok(())
    }
}

/// Input parameters for issuing a single-use expiring console recovery challenge.
pub struct IssueConsoleChallengeInput<'a> {
    pub key_id: &'a str,
    pub local_console_tty: &'a str,
    pub entropy: [u8; 32],
    pub now_ms: u64,
    pub ttl_ms: u64,
}

/// Machine-issued, single-use, expiring console challenge preventing replay and caller-chosen
/// nonces.
#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConsoleRecoveryChallenge {
    pub challenge_id: alloc::string::String,
    pub node_id: alloc::string::String,
    pub generation: u64,
    pub key_id: alloc::string::String,
    pub local_console_tty: alloc::string::String,
    pub nonce_hex: alloc::string::String,
    pub issued_at_ms: u64,
    pub expires_at_ms: u64,
}

/// Proof presented at the local console for Break-Glass Local Recovery.
#[derive(Clone, Debug, Eq, PartialEq)]
#[octet::sealed_enum]
pub enum BreakGlassRecoveryProof {
    /// Offline `2-of-4` GF(256) Shamir KEK reconstruction (e.g. metal/paper shard + FIDO2/YubiKey).
    OfflineTwoOfFourShares {
        shares: alloc::vec::Vec<crate::frost_custody::DomainAssignedKekShare>,
    },
    /// Asymmetric physical hardware-key console assertion over a machine-issued single-use
    /// [`ConsoleRecoveryChallenge`].
    PhysicalHardwareKeyConsole {
        key_id: alloc::string::String,
        root_kind: crate::frost_custody::HardwareAttestationRootKind,
        local_console_tty: alloc::string::String,
        challenge_nonce_hex: alloc::string::String,
        signature_bytes: alloc::vec::Vec<u8>,
    },
}

/// Parameters for executing local break-glass recovery (strictly injected clock, zero I/O).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BreakGlassRecoveryRequest {
    pub actor: alloc::string::String,
    pub reason: alloc::string::String,
    pub requested_scopes: alloc::vec::Vec<BreakGlassRecoveryScope>,
    pub requested_ttl_secs: u64,
    pub is_delegation_requested: bool,
    pub prev_audit_receipt_ref: Option<alloc::string::String>,
    pub now_ms: u64,
    pub proof: BreakGlassRecoveryProof,
}

/// Strictly local, single-node, non-delegable, `<= 15m` recovery capability minted by break-glass.
#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BreakGlassRecoveryCapability {
    pub schema: alloc::string::String,
    pub capability_id: alloc::string::String,
    pub node_id: alloc::string::String,
    pub is_delegable: bool,
    pub scopes: alloc::vec::Vec<BreakGlassRecoveryScope>,
    pub issued_at_ms: u64,
    pub expires_at_ms: u64,
    pub token: alloc::string::String,
    pub capability_ref: alloc::string::String,
}

/// Output produced when [`super::BreakGlassLocalRecoveryMachine::execute`] succeeds.
#[derive(Clone, Debug)]
pub struct BreakGlassRecoveryOutcome {
    pub recovered_kek: Option<crate::policy::ClusterKek>,
    pub capability: BreakGlassRecoveryCapability,
    pub audit_receipt: super::BreakGlassLocalAuditReceipt,
}

pub(super) struct VerifiedBreakGlassProof {
    pub(super) recovered_kek: Option<crate::policy::ClusterKek>,
    pub(super) cap_signing_key: crate::tokens::CapabilityAuthorityKey,
    pub(super) recovery_method: alloc::string::String,
    pub(super) participating_domains: alloc::vec::Vec<alloc::string::String>,
}
