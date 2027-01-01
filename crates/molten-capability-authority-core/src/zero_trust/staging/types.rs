/// Canonical schema tag for [`super::LegacyMigrationAuditReceipt`].
pub const LEGACY_MIGRATION_AUDIT_RECEIPT_SCHEMA: &str = "molten.authority.legacy-migration-audit-receipt.v1";
/// Canonical schema tag for [`super::RolloutTransitionReceipt`].
pub const ROLLOUT_TRANSITION_RECEIPT_SCHEMA: &str = "molten.authority.zero-trust-rollout-transition-receipt.v1";
/// Hard upper bound on `Audit` soak duration in seconds (30 days).
pub const MAX_AUDIT_SOAK_DURATION_SECS: u64 = 2_592_000;
/// Hard upper bound on prerequisite receipt age in seconds (7 days).
pub const MAX_ROLLOUT_PREREQUISITE_AGE_SECS: u64 = 604_800;

/// Explicit zero-trust rollout enforcement phase.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[octet::sealed_enum]
pub enum RolloutPhase {
    Audit,
    Enforce,
}

impl RolloutPhase {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Audit => "audit",
            Self::Enforce => "enforce",
        }
    }
}

/// Legacy authentication/transport/packaging surfaces revoked upon promotion to `Enforce`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[octet::sealed_enum]
pub enum LegacySurfaceKind {
    LoopbackHttp,
    StandingCredential,
    ClassicalOnlyHandshake,
    UnprovedUnpkgBundle,
    SingleKeyRootAuthority,
}

impl LegacySurfaceKind {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::LoopbackHttp => "legacy-loopback-http",
            Self::StandingCredential => "legacy-standing-credential",
            Self::ClassicalOnlyHandshake => "legacy-classical-only-handshake",
            Self::UnprovedUnpkgBundle => "legacy-unproved-unpkg-bundle",
            Self::SingleKeyRootAuthority => "legacy-single-key-root-authority",
        }
    }
}

/// Bounded `Audit` soak evidence required before promoting to `Enforce`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuditSoakReceipt {
    pub cohort_id: alloc::string::String,
    pub target_generation: u64,
    pub soak_duration_secs: u64,
    pub unmigrated_critical_callers: u64,
    pub recorded_at_secs: u64,
    pub receipt_ref: alloc::string::String,
}

/// Policy thresholds for a cohort's `Audit -> Enforce` rollout state machine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ZeroTrustRolloutPolicy {
    pub cohort_id: alloc::string::String,
    pub target_generation: u64,
    pub min_soak_duration_secs: u64,
    pub max_receipt_age_secs: u64,
}

/// Promotion inputs evaluated by [`super::ZeroTrustRolloutMachine::promote_to_enforce`].
pub struct PromoteToEnforceRequest<'a> {
    pub soak_receipt: Option<&'a AuditSoakReceipt>,
    pub threshold_waiver: Option<&'a crate::zero_trust::ephemeral_lease::VerifiedThresholdQuorumWitness>,
    pub break_glass_drill: Option<&'a crate::zero_trust::ephemeral_lease::VerifiedBreakGlassDrillWitness>,
    pub now_secs: u64,
}

/// Verified authorization proof required for controlled emergency rollback `Enforce -> Audit`.
#[octet::sealed_enum]
pub enum RolloutRollbackAuthorization<'a> {
    ThresholdQuorum(&'a crate::zero_trust::ephemeral_lease::VerifiedThresholdQuorumWitness),
    AuthenticatedBreakGlass(&'a crate::zero_trust::ephemeral_lease::VerifiedBreakGlassDrillWitness),
}
