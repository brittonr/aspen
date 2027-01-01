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
mod types;

pub use fsm::ZeroTrustRolloutMachine;
pub use types::*;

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
