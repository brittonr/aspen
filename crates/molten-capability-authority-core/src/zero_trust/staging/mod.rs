//! Pure `#![no_std]` two-phase `Audit -> Enforce` rollout state machine (Zero-Trust `t8`).
//!
//! Gates revocation of legacy unauthenticated loopback HTTP, standing credentials, classical-only
//! or unproved-`.unpkg` mesh handshakes, and single-key root authority behind an explicit two-phase
//! rollout:
//! - In [`RolloutPhase::Audit`], zero-trust checks run in shadow mode and emit canonical Preserves
//!   migration-audit receipts without breaking live traffic.
//! - Promoting [`RolloutPhase::Audit`] -> [`RolloutPhase::Enforce`] fails closed unless BOTH:
//!   1. A bounded [`AuditSoakReceipt`] proves zero unmigrated critical callers (or an explicit
//!      verified `2-of-4` [`VerifiedThresholdQuorumWitness`] waiver for `RolloutAuditWaiver`), AND
//!   2. A fresh verified offline [`VerifiedBreakGlassDrillWitness`] bound to the target cohort and
//!      generation proves zero-network, zero-Raft Break-Glass Local Recovery succeeded.
//! - Controlled emergency rollback [`RolloutPhase::Enforce`] -> [`RolloutPhase::Audit`] requires
//!   either a verified `2-of-4` threshold quorum witness (`RolloutEmergencyRollback`) or an
//!   authenticated offline Break-Glass Local Recovery witness.

mod encode;
mod fsm;

pub use fsm::ZeroTrustRolloutMachine;

/// Canonical schema tag for [`LegacyMigrationAuditReceipt`].
pub const LEGACY_MIGRATION_AUDIT_RECEIPT_SCHEMA: &str = "molten.authority.legacy-migration-audit-receipt.v1";
/// Canonical schema tag for [`RolloutTransitionReceipt`].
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

/// Promotion inputs evaluated by [`ZeroTrustRolloutMachine::promote_to_enforce`].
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

/// Exact typed errors emitted by [`ZeroTrustRolloutMachine`].
#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum RolloutTransitionError {
    InvalidPolicyBounds,
    AlreadyInEnforce,
    AlreadyInAudit,
    MissingAuditSoakReceipt,
    InvalidSoakReceiptRef,
    SoakCohortOrGenerationMismatch,
    SoakDurationOutOfBounds,
    SoakReceiptStaleOrFuture,
    UnmigratedCriticalCallersRequireThresholdWaiver { count: u64 },
    InvalidThresholdWaiverAction,
    ThresholdWaiverCohortOrGenerationMismatch,
    MissingBreakGlassDrillWitness,
    BreakGlassDrillCohortOrGenerationMismatch,
    BreakGlassDrillStaleOrFuture,
    InvalidRollbackAction,
    RollbackCohortOrGenerationMismatch,
    RollbackWitnessStaleOrFuture,
}

impl core::fmt::Display for RolloutTransitionError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::InvalidPolicyBounds => f.write_str("invalid zero-trust rollout policy bounds"),
            Self::AlreadyInEnforce => f.write_str("cohort is already in Enforce phase"),
            Self::AlreadyInAudit => f.write_str("cohort is already in Audit phase"),
            Self::MissingAuditSoakReceipt => {
                f.write_str("Audit -> Enforce promotion requires a bounded Audit soak receipt")
            }
            Self::InvalidSoakReceiptRef => f.write_str("Audit soak receipt_ref must be a canonical blake3 ref"),
            Self::SoakCohortOrGenerationMismatch => {
                f.write_str("Audit soak receipt cohort_id or target_generation does not match rollout policy")
            }
            Self::SoakDurationOutOfBounds => {
                f.write_str("Audit soak duration is below minimum threshold or exceeds maximum bound")
            }
            Self::SoakReceiptStaleOrFuture => f.write_str("Audit soak receipt timestamp is stale or in the future"),
            Self::UnmigratedCriticalCallersRequireThresholdWaiver { count } => {
                write!(f, "Audit soak recorded {count} unmigrated critical caller(s); requires 2-of-4 threshold waiver")
            }
            Self::InvalidThresholdWaiverAction => {
                f.write_str("threshold waiver witness must authorize RolloutAuditWaiver")
            }
            Self::ThresholdWaiverCohortOrGenerationMismatch => {
                f.write_str("threshold waiver cohort_id or target_generation mismatch")
            }
            Self::MissingBreakGlassDrillWitness => f.write_str(
                "Audit -> Enforce promotion requires a verified offline Break-Glass Local Recovery drill witness",
            ),
            Self::BreakGlassDrillCohortOrGenerationMismatch => {
                f.write_str("break-glass drill witness cohort_id or target_generation mismatch")
            }
            Self::BreakGlassDrillStaleOrFuture => {
                f.write_str("break-glass drill witness timestamp is stale or in the future")
            }
            Self::InvalidRollbackAction => {
                f.write_str("threshold rollback witness must authorize RolloutEmergencyRollback")
            }
            Self::RollbackCohortOrGenerationMismatch => {
                f.write_str("emergency rollback witness cohort_id or target_generation mismatch")
            }
            Self::RollbackWitnessStaleOrFuture => {
                f.write_str("emergency rollback witness timestamp is stale or in the future")
            }
        }
    }
}

impl core::error::Error for RolloutTransitionError {}

/// Canonical Preserves receipt emitted whenever a legacy surface is evaluated in `Audit` or
/// `Enforce`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LegacyMigrationAuditReceipt {
    pub schema: alloc::string::String,
    pub cohort_id: alloc::string::String,
    pub target_generation: u64,
    pub phase: RolloutPhase,
    pub surface: LegacySurfaceKind,
    pub decision: alloc::string::String,
    pub caller_ref: alloc::string::String,
    pub value: molten_preserves_core::model::PackedValue,
    pub receipt_ref: alloc::string::String,
}

/// Evaluation outcome of a legacy surface under the active [`RolloutPhase`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LegacySurfaceEvaluation {
    /// `Audit` phase: shadow-mode migration audit receipt emitted without breaking live traffic.
    ShadowAuditAllowed(LegacyMigrationAuditReceipt),
    /// `Enforce` phase: legacy surface revoked and denied fail-closed.
    EnforcedDenied(LegacyMigrationAuditReceipt),
}

/// Canonical Preserves receipt emitted upon a verified `Audit -> Enforce` promotion or
/// `Enforce -> Audit` emergency rollback.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RolloutTransitionReceipt {
    pub schema: alloc::string::String,
    pub cohort_id: alloc::string::String,
    pub target_generation: u64,
    pub from_phase: RolloutPhase,
    pub to_phase: RolloutPhase,
    pub soak_receipt_ref: Option<alloc::string::String>,
    pub waiver_or_rollback_witness_ref: Option<alloc::string::String>,
    pub break_glass_drill_witness_ref: Option<alloc::string::String>,
    pub transitioned_at_secs: u64,
    pub value: molten_preserves_core::model::PackedValue,
    pub receipt_ref: alloc::string::String,
}
