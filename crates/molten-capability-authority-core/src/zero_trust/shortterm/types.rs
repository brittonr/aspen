//! Custody domains, threshold root approval claims, break-glass drill claims, and error variants
//! (`t6`).

/// Four primary `2-of-4` root custody domains plus optional secondary mobile approver (`t6`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[octet::sealed_enum]
pub enum RootCustodyDomain {
    /// Shard 1: Primary pocket anchor (iPhone Apple Secure Enclave + Face ID).
    IphoneSecureEnclaveFaceId,
    /// Shard 2: Mac Pro Apple Silicon Secure Enclave.
    MacProAppleSiliconSecureEnclave,
    /// Shard 3: Physical FIDO2 / YubiKey PIV.
    PhysicalFido2YubiKey,
    /// Shard 4: Offline metal / paper recovery shard.
    OfflineMetalPaperRecoveryShard,
    /// Optional secondary mobile approver (never displaces Shard 1 as primary pocket anchor).
    AndroidStrongBoxSecondary,
}

impl RootCustodyDomain {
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

    #[must_use]
    pub const fn is_primary_slot(self) -> bool {
        !matches!(self, Self::AndroidStrongBoxSecondary)
    }
}

/// Root authority action governed by `2-of-4` FROST / threshold custody.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[octet::sealed_enum]
pub enum ThresholdRootAction {
    TrustAnchorRotation,
    RootPolicyRotation,
    RolloutAuditWaiver,
    RolloutEmergencyRollback,
}

impl ThresholdRootAction {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::TrustAnchorRotation => "trust-anchor-rotation",
            Self::RootPolicyRotation => "root-policy-rotation",
            Self::RolloutAuditWaiver => "rollout-audit-waiver",
            Self::RolloutEmergencyRollback => "rollout-emergency-rollback",
        }
    }
}

/// Untrusted `2-of-4` threshold quorum approval claim verified via
/// [`super::ThresholdApprovalVerifierPort`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThresholdRootApprovalClaim {
    pub action: ThresholdRootAction,
    pub cohort_id: alloc::string::String,
    pub target_generation: u64,
    pub primary_pocket_anchor: RootCustodyDomain,
    pub participating_domains: alloc::vec::Vec<RootCustodyDomain>,
    pub quorum_receipt_ref: alloc::string::String,
    pub recorded_at_secs: u64,
}

/// Untrusted offline Break-Glass Local Recovery drill receipt claim verified via
/// [`super::BreakGlassDrillVerifierPort`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BreakGlassDrillReceiptClaim {
    pub node_id: alloc::string::String,
    pub cohort_id: alloc::string::String,
    pub target_generation: u64,
    pub receipt_ref: alloc::string::String,
    pub capability_ref: alloc::string::String,
    pub recovery_method: alloc::string::String,
    pub ttl_secs: u64,
    pub is_delegable: bool,
    pub requires_network: bool,
    pub requires_raft_quorum: bool,
    pub mandatory_kek_rotation_required: bool,
    pub recorded_at_secs: u64,
}

/// Exact typed errors for `t6` threshold quorum and break-glass drill witness admission.
#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum ThresholdWitnessError {
    UnwiredThresholdVerifier,
    UnwiredBreakGlassDrillVerifier,
    InvalidCohortOrNodeId,
    InvalidGeneration,
    InvalidContentRef(&'static str),
    PrimaryPocketAnchorDisplaced,
    InsufficientThresholdQuorum,
    DuplicateCustodyDomain,
    BreakGlassViolatesOfflineInvariant,
    BreakGlassDelegationForbidden,
    BreakGlassTtlExceedsCeiling,
    BreakGlassRotationRequired,
    ReceiptInFutureOrExpired,
    VerifierDenied(alloc::string::String),
}

impl core::fmt::Display for ThresholdWitnessError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::UnwiredThresholdVerifier => f.write_str("threshold quorum verifier port is not wired (fail-closed)"),
            Self::UnwiredBreakGlassDrillVerifier => {
                f.write_str("break-glass drill verifier port is not wired (fail-closed)")
            }
            Self::InvalidCohortOrNodeId => f.write_str("invalid cohort_id or node_id"),
            Self::InvalidGeneration => f.write_str("target_generation must be >= 1"),
            Self::InvalidContentRef(field) => write!(f, "invalid canonical blake3 ref for {field}"),
            Self::PrimaryPocketAnchorDisplaced => {
                f.write_str("Shard 1 primary pocket anchor must remain IphoneSecureEnclaveFaceId")
            }
            Self::InsufficientThresholdQuorum => {
                f.write_str("threshold root action requires at least 2 distinct domains")
            }
            Self::DuplicateCustodyDomain => f.write_str("duplicate custody domain in threshold quorum claim"),
            Self::BreakGlassViolatesOfflineInvariant => f.write_str(
                "break-glass drill receipt must satisfy requires_network=false and requires_raft_quorum=false",
            ),
            Self::BreakGlassDelegationForbidden => {
                f.write_str("break-glass local recovery capability must be non-delegable")
            }
            Self::BreakGlassTtlExceedsCeiling => f.write_str("break-glass local recovery TTL must be 1..=900s"),
            Self::BreakGlassRotationRequired => {
                f.write_str("break-glass drill receipt must record mandatory_kek_rotation_required=true")
            }
            Self::ReceiptInFutureOrExpired => {
                f.write_str("threshold or break-glass receipt timestamp is future or expired")
            }
            Self::VerifierDenied(msg) => write!(f, "cryptographic verifier denied receipt: {msg}"),
        }
    }
}

impl core::error::Error for ThresholdWitnessError {}
