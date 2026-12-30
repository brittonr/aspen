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

use alloc::string::String;
use alloc::vec;

use molten_preserves_core::build;
use molten_preserves_core::identity::validate_ref;
use molten_preserves_core::model::PackedValue;

use super::attestation::is_valid_cohort_ref;
use super::ephemeral_lease::ThresholdRootAction;
use super::ephemeral_lease::VerifiedBreakGlassDrillWitness;
use super::ephemeral_lease::VerifiedThresholdQuorumWitness;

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
    pub cohort_id: String,
    pub target_generation: u64,
    pub soak_duration_secs: u64,
    pub unmigrated_critical_callers: u64,
    pub recorded_at_secs: u64,
    pub receipt_ref: String,
}

/// Policy thresholds for a cohort's `Audit -> Enforce` rollout state machine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ZeroTrustRolloutPolicy {
    pub cohort_id: String,
    pub target_generation: u64,
    pub min_soak_duration_secs: u64,
    pub max_receipt_age_secs: u64,
}

/// Promotion inputs evaluated by [`ZeroTrustRolloutMachine::promote_to_enforce`].
pub struct PromoteToEnforceRequest<'a> {
    pub soak_receipt: Option<&'a AuditSoakReceipt>,
    pub threshold_waiver: Option<&'a VerifiedThresholdQuorumWitness>,
    pub break_glass_drill: Option<&'a VerifiedBreakGlassDrillWitness>,
    pub now_secs: u64,
}

/// Verified authorization proof required for controlled emergency rollback `Enforce -> Audit`.
pub enum RolloutRollbackAuthorization<'a> {
    ThresholdQuorum(&'a VerifiedThresholdQuorumWitness),
    AuthenticatedBreakGlass(&'a VerifiedBreakGlassDrillWitness),
}

/// Exact typed errors emitted by [`ZeroTrustRolloutMachine`].
#[derive(Debug, Clone, PartialEq, Eq)]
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
    pub schema: String,
    pub cohort_id: String,
    pub target_generation: u64,
    pub phase: RolloutPhase,
    pub surface: LegacySurfaceKind,
    pub decision: String,
    pub caller_ref: String,
    pub value: PackedValue,
    pub receipt_ref: String,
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
    pub schema: String,
    pub cohort_id: String,
    pub target_generation: u64,
    pub from_phase: RolloutPhase,
    pub to_phase: RolloutPhase,
    pub soak_receipt_ref: Option<String>,
    pub waiver_or_rollback_witness_ref: Option<String>,
    pub break_glass_drill_witness_ref: Option<String>,
    pub transitioned_at_secs: u64,
    pub value: PackedValue,
    pub receipt_ref: String,
}

/// Pure `#![no_std]` two-phase `Audit -> Enforce` rollout state machine.
///
/// Always initializes in [`RolloutPhase::Audit`]; direct construction in `Enforce` is
/// unrepresentable by design.
// r[impl molten.authority.two_phase_audit_to_enforce_rollout]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ZeroTrustRolloutMachine {
    policy: ZeroTrustRolloutPolicy,
    phase: RolloutPhase,
    last_transition_receipt_ref: Option<String>,
}

impl ZeroTrustRolloutMachine {
    /// Initializes a new cohort rollout machine strictly in [`RolloutPhase::Audit`].
    pub fn new(policy: ZeroTrustRolloutPolicy) -> core::result::Result<Self, RolloutTransitionError> {
        if !is_valid_cohort_ref(&policy.cohort_id)
            || policy.target_generation == 0
            || policy.min_soak_duration_secs == 0
            || policy.min_soak_duration_secs > MAX_AUDIT_SOAK_DURATION_SECS
            || policy.max_receipt_age_secs == 0
            || policy.max_receipt_age_secs > MAX_ROLLOUT_PREREQUISITE_AGE_SECS
        {
            return Err(RolloutTransitionError::InvalidPolicyBounds);
        }
        Ok(Self {
            policy,
            phase: RolloutPhase::Audit,
            last_transition_receipt_ref: None,
        })
    }

    #[must_use]
    pub const fn phase(&self) -> RolloutPhase {
        self.phase
    }

    #[must_use]
    pub const fn policy(&self) -> &ZeroTrustRolloutPolicy {
        &self.policy
    }

    #[must_use]
    pub fn last_transition_receipt_ref(&self) -> Option<&str> {
        self.last_transition_receipt_ref.as_deref()
    }

    /// Evaluates a legacy surface (`LoopbackHttp`, `StandingCredential`, `ClassicalOnlyHandshake`,
    /// `UnprovedUnpkgBundle`, `SingleKeyRootAuthority`) under the active rollout phase.
    #[must_use]
    pub fn evaluate_legacy_surface(&self, surface: LegacySurfaceKind, caller_ref: &str) -> LegacySurfaceEvaluation {
        let decision = match self.phase {
            RolloutPhase::Audit => "shadow-audit",
            RolloutPhase::Enforce => "deny-enforced",
        };
        let value = build::record("legacy-migration-audit-receipt-v1", vec![
            build::string(LEGACY_MIGRATION_AUDIT_RECEIPT_SCHEMA),
            build::record("cohort-id", vec![build::string(&self.policy.cohort_id)]),
            build::record("target-generation", vec![build::u64_value(self.policy.target_generation)]),
            build::record("phase", vec![build::string(self.phase.as_str())]),
            build::record("surface", vec![build::string(surface.as_str())]),
            build::record("decision", vec![build::string(decision)]),
            build::record("caller-ref", vec![build::string(caller_ref)]),
        ]);
        let receipt = LegacyMigrationAuditReceipt {
            schema: String::from(LEGACY_MIGRATION_AUDIT_RECEIPT_SCHEMA),
            cohort_id: self.policy.cohort_id.clone(),
            target_generation: self.policy.target_generation,
            phase: self.phase,
            surface,
            decision: String::from(decision),
            caller_ref: String::from(caller_ref),
            receipt_ref: build::canonical_hash(&value),
            value,
        };
        match self.phase {
            RolloutPhase::Audit => LegacySurfaceEvaluation::ShadowAuditAllowed(receipt),
            RolloutPhase::Enforce => LegacySurfaceEvaluation::EnforcedDenied(receipt),
        }
    }

    /// Promotes `Audit -> Enforce` fail-closed only when BOTH a bounded `Audit` soak receipt (zero
    /// unmigrated critical callers or verified `2-of-4` waiver) AND a fresh verified offline
    /// Break-Glass Local Recovery drill witness for the active cohort/generation are verified.
    pub fn promote_to_enforce(
        &mut self,
        request: &PromoteToEnforceRequest<'_>,
    ) -> core::result::Result<RolloutTransitionReceipt, RolloutTransitionError> {
        if self.phase == RolloutPhase::Enforce {
            return Err(RolloutTransitionError::AlreadyInEnforce);
        }
        let soak = request.soak_receipt.ok_or(RolloutTransitionError::MissingAuditSoakReceipt)?;
        self.verify_soak_and_waiver(soak, request.threshold_waiver, request.now_secs)?;

        let drill = request.break_glass_drill.ok_or(RolloutTransitionError::MissingBreakGlassDrillWitness)?;
        self.verify_break_glass_drill_binding(drill, request.now_secs)?;

        let waiver_ref = request.threshold_waiver.map(|w| String::from(w.witness_ref()));
        let receipt = build_transition_receipt(TransitionReceiptInput {
            policy: &self.policy,
            from_phase: RolloutPhase::Audit,
            to_phase: RolloutPhase::Enforce,
            soak_receipt_ref: Some(soak.receipt_ref.clone()),
            waiver_or_rollback_witness_ref: waiver_ref,
            break_glass_drill_witness_ref: Some(String::from(drill.witness_ref())),
            transitioned_at_secs: request.now_secs,
        });
        self.phase = RolloutPhase::Enforce;
        self.last_transition_receipt_ref = Some(receipt.receipt_ref.clone());
        Ok(receipt)
    }

    /// Executes controlled emergency rollback `Enforce -> Audit` gated by a verified `2-of-4`
    /// threshold rollback approval OR an authenticated offline Break-Glass Local Recovery witness.
    pub fn emergency_rollback_to_audit(
        &mut self,
        authorization: RolloutRollbackAuthorization<'_>,
        now_secs: u64,
    ) -> core::result::Result<RolloutTransitionReceipt, RolloutTransitionError> {
        if self.phase == RolloutPhase::Audit {
            return Err(RolloutTransitionError::AlreadyInAudit);
        }
        let (waiver_or_rollback_ref, drill_ref) = match authorization {
            RolloutRollbackAuthorization::ThresholdQuorum(witness) => {
                if witness.action() != ThresholdRootAction::RolloutEmergencyRollback {
                    return Err(RolloutTransitionError::InvalidRollbackAction);
                }
                if witness.cohort_id() != self.policy.cohort_id
                    || witness.target_generation() != self.policy.target_generation
                {
                    return Err(RolloutTransitionError::RollbackCohortOrGenerationMismatch);
                }
                if !self.is_fresh(witness.recorded_at_secs(), now_secs) {
                    return Err(RolloutTransitionError::RollbackWitnessStaleOrFuture);
                }
                (Some(String::from(witness.witness_ref())), None)
            }
            RolloutRollbackAuthorization::AuthenticatedBreakGlass(drill) => {
                if drill.cohort_id() != self.policy.cohort_id
                    || drill.target_generation() != self.policy.target_generation
                {
                    return Err(RolloutTransitionError::RollbackCohortOrGenerationMismatch);
                }
                if !self.is_fresh(drill.recorded_at_secs(), now_secs) {
                    return Err(RolloutTransitionError::RollbackWitnessStaleOrFuture);
                }
                (None, Some(String::from(drill.witness_ref())))
            }
        };

        let receipt = build_transition_receipt(TransitionReceiptInput {
            policy: &self.policy,
            from_phase: RolloutPhase::Enforce,
            to_phase: RolloutPhase::Audit,
            soak_receipt_ref: None,
            waiver_or_rollback_witness_ref: waiver_or_rollback_ref,
            break_glass_drill_witness_ref: drill_ref,
            transitioned_at_secs: now_secs,
        });
        self.phase = RolloutPhase::Audit;
        self.last_transition_receipt_ref = Some(receipt.receipt_ref.clone());
        Ok(receipt)
    }

    fn verify_soak_and_waiver(
        &self,
        soak: &AuditSoakReceipt,
        waiver: Option<&VerifiedThresholdQuorumWitness>,
        now_secs: u64,
    ) -> core::result::Result<(), RolloutTransitionError> {
        if validate_ref(&soak.receipt_ref).is_err() {
            return Err(RolloutTransitionError::InvalidSoakReceiptRef);
        }
        if soak.cohort_id != self.policy.cohort_id || soak.target_generation != self.policy.target_generation {
            return Err(RolloutTransitionError::SoakCohortOrGenerationMismatch);
        }
        if soak.soak_duration_secs < self.policy.min_soak_duration_secs
            || soak.soak_duration_secs > MAX_AUDIT_SOAK_DURATION_SECS
        {
            return Err(RolloutTransitionError::SoakDurationOutOfBounds);
        }
        if !self.is_fresh(soak.recorded_at_secs, now_secs) {
            return Err(RolloutTransitionError::SoakReceiptStaleOrFuture);
        }
        if soak.unmigrated_critical_callers > 0 {
            let Some(waiver_witness) = waiver else {
                return Err(RolloutTransitionError::UnmigratedCriticalCallersRequireThresholdWaiver {
                    count: soak.unmigrated_critical_callers,
                });
            };
            if waiver_witness.action() != ThresholdRootAction::RolloutAuditWaiver {
                return Err(RolloutTransitionError::InvalidThresholdWaiverAction);
            }
            if waiver_witness.cohort_id() != self.policy.cohort_id
                || waiver_witness.target_generation() != self.policy.target_generation
            {
                return Err(RolloutTransitionError::ThresholdWaiverCohortOrGenerationMismatch);
            }
            if !self.is_fresh(waiver_witness.recorded_at_secs(), now_secs) {
                return Err(RolloutTransitionError::SoakReceiptStaleOrFuture);
            }
        }
        Ok(())
    }

    fn verify_break_glass_drill_binding(
        &self,
        drill: &VerifiedBreakGlassDrillWitness,
        now_secs: u64,
    ) -> core::result::Result<(), RolloutTransitionError> {
        if drill.cohort_id() != self.policy.cohort_id || drill.target_generation() != self.policy.target_generation {
            return Err(RolloutTransitionError::BreakGlassDrillCohortOrGenerationMismatch);
        }
        if !self.is_fresh(drill.recorded_at_secs(), now_secs) {
            return Err(RolloutTransitionError::BreakGlassDrillStaleOrFuture);
        }
        Ok(())
    }

    const fn is_fresh(&self, recorded_at_secs: u64, now_secs: u64) -> bool {
        recorded_at_secs <= now_secs && now_secs.saturating_sub(recorded_at_secs) <= self.policy.max_receipt_age_secs
    }
}

struct TransitionReceiptInput<'a> {
    policy: &'a ZeroTrustRolloutPolicy,
    from_phase: RolloutPhase,
    to_phase: RolloutPhase,
    soak_receipt_ref: Option<String>,
    waiver_or_rollback_witness_ref: Option<String>,
    break_glass_drill_witness_ref: Option<String>,
    transitioned_at_secs: u64,
}

fn build_transition_receipt(input: TransitionReceiptInput<'_>) -> RolloutTransitionReceipt {
    let TransitionReceiptInput {
        policy,
        from_phase,
        to_phase,
        soak_receipt_ref,
        waiver_or_rollback_witness_ref,
        break_glass_drill_witness_ref,
        transitioned_at_secs,
    } = input;
    let value = build::record("zero-trust-rollout-transition-receipt-v1", vec![
        build::string(ROLLOUT_TRANSITION_RECEIPT_SCHEMA),
        build::record("cohort-id", vec![build::string(&policy.cohort_id)]),
        build::record("target-generation", vec![build::u64_value(policy.target_generation)]),
        build::record("from-phase", vec![build::string(from_phase.as_str())]),
        build::record("to-phase", vec![build::string(to_phase.as_str())]),
        optional_text_field("soak-receipt-ref", soak_receipt_ref.as_deref()),
        optional_text_field("waiver-or-rollback-witness-ref", waiver_or_rollback_witness_ref.as_deref()),
        optional_text_field("break-glass-drill-witness-ref", break_glass_drill_witness_ref.as_deref()),
        build::record("transitioned-at-secs", vec![build::u64_value(transitioned_at_secs)]),
    ]);
    RolloutTransitionReceipt {
        schema: String::from(ROLLOUT_TRANSITION_RECEIPT_SCHEMA),
        cohort_id: policy.cohort_id.clone(),
        target_generation: policy.target_generation,
        from_phase,
        to_phase,
        soak_receipt_ref,
        waiver_or_rollback_witness_ref,
        break_glass_drill_witness_ref,
        transitioned_at_secs,
        receipt_ref: build::canonical_hash(&value),
        value,
    }
}

fn optional_text_field(label: &'static str, value: Option<&str>) -> PackedValue {
    match value {
        Some(text) => build::record(label, vec![build::record("some", vec![build::string(text)])]),
        None => build::record(label, vec![build::record("none", alloc::vec::Vec::new())]),
    }
}
