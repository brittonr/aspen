//! State machine transitions for two-phase `Audit -> Enforce` zero-trust rollout.

use super::*;

/// Pure `#![no_std]` two-phase `Audit -> Enforce` rollout state machine.
///
/// Always initializes in [`RolloutPhase::Audit`]; direct construction in `Enforce` is
/// unrepresentable by design.
// r[impl molten.authority.two_phase_audit_to_enforce_rollout]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ZeroTrustRolloutMachine {
    policy: ZeroTrustRolloutPolicy,
    phase: RolloutPhase,
    last_transition_receipt_ref: Option<alloc::string::String>,
}

#[derive(Clone, Copy)]
struct FreshnessWindow {
    recorded_at_secs: u64,
    now_secs: u64,
}

impl ZeroTrustRolloutMachine {
    /// Initializes a new cohort rollout machine strictly in [`RolloutPhase::Audit`].
    pub fn new(policy: ZeroTrustRolloutPolicy) -> core::result::Result<Self, RolloutTransitionError> {
        let has_invalid_identity =
            !crate::zero_trust::attestation::is_valid_cohort_ref(&policy.cohort_id) || policy.target_generation == 0;
        let has_invalid_soak =
            policy.min_soak_duration_secs == 0 || policy.min_soak_duration_secs > MAX_AUDIT_SOAK_DURATION_SECS;
        let has_invalid_age =
            policy.max_receipt_age_secs == 0 || policy.max_receipt_age_secs > MAX_ROLLOUT_PREREQUISITE_AGE_SECS;
        if has_invalid_identity || has_invalid_soak || has_invalid_age {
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
        let value = molten_preserves_core::build::record("legacy-migration-audit-receipt-v1", alloc::vec![
            molten_preserves_core::build::string(LEGACY_MIGRATION_AUDIT_RECEIPT_SCHEMA),
            molten_preserves_core::build::record("cohort-id", alloc::vec![molten_preserves_core::build::string(
                &self.policy.cohort_id
            )]),
            molten_preserves_core::build::record("target-generation", alloc::vec![
                molten_preserves_core::build::u64_value(self.policy.target_generation)
            ]),
            molten_preserves_core::build::record("phase", alloc::vec![molten_preserves_core::build::string(
                self.phase.as_str()
            )]),
            molten_preserves_core::build::record("surface", alloc::vec![molten_preserves_core::build::string(
                surface.as_str()
            )]),
            molten_preserves_core::build::record("decision", alloc::vec![molten_preserves_core::build::string(
                decision
            )]),
            molten_preserves_core::build::record("caller-ref", alloc::vec![molten_preserves_core::build::string(
                caller_ref
            )]),
        ]);
        let receipt_ref = molten_preserves_core::build::canonical_hash(&value);
        debug_assert!(!decision.is_empty());
        debug_assert!(!receipt_ref.is_empty());
        let receipt = LegacyMigrationAuditReceipt {
            schema: alloc::string::String::from(LEGACY_MIGRATION_AUDIT_RECEIPT_SCHEMA),
            cohort_id: self.policy.cohort_id.clone(),
            target_generation: self.policy.target_generation,
            phase: self.phase,
            surface,
            decision: alloc::string::String::from(decision),
            caller_ref: alloc::string::String::from(caller_ref),
            receipt_ref,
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

        let waiver_ref = request.threshold_waiver.map(|w| alloc::string::String::from(w.witness_ref()));
        let receipt = super::encode::build_transition_receipt(super::encode::TransitionReceiptInput {
            policy: &self.policy,
            from_phase: RolloutPhase::Audit,
            to_phase: RolloutPhase::Enforce,
            soak_receipt_ref: Some(soak.receipt_ref.clone()),
            waiver_or_rollback_witness_ref: waiver_ref,
            break_glass_drill_witness_ref: Some(alloc::string::String::from(drill.witness_ref())),
            transitioned_at_secs: request.now_secs,
        });
        self.phase = RolloutPhase::Enforce;
        self.last_transition_receipt_ref = Some(receipt.receipt_ref.clone());
        debug_assert_eq!(self.phase, RolloutPhase::Enforce);
        debug_assert!(!receipt.receipt_ref.is_empty());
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
                if witness.action() != crate::zero_trust::ephemeral_lease::ThresholdRootAction::RolloutEmergencyRollback
                {
                    return Err(RolloutTransitionError::InvalidRollbackAction);
                }
                if witness.cohort_id() != self.policy.cohort_id
                    || witness.target_generation() != self.policy.target_generation
                {
                    return Err(RolloutTransitionError::RollbackCohortOrGenerationMismatch);
                }
                if !self.is_fresh(FreshnessWindow {
                    recorded_at_secs: witness.recorded_at_secs(),
                    now_secs,
                }) {
                    return Err(RolloutTransitionError::RollbackWitnessStaleOrFuture);
                }
                (Some(alloc::string::String::from(witness.witness_ref())), None)
            }
            RolloutRollbackAuthorization::AuthenticatedBreakGlass(drill) => {
                if drill.cohort_id() != self.policy.cohort_id
                    || drill.target_generation() != self.policy.target_generation
                {
                    return Err(RolloutTransitionError::RollbackCohortOrGenerationMismatch);
                }
                if !self.is_fresh(FreshnessWindow {
                    recorded_at_secs: drill.recorded_at_secs(),
                    now_secs,
                }) {
                    return Err(RolloutTransitionError::RollbackWitnessStaleOrFuture);
                }
                (None, Some(alloc::string::String::from(drill.witness_ref())))
            }
        };

        let receipt = super::encode::build_transition_receipt(super::encode::TransitionReceiptInput {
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
        debug_assert_eq!(self.phase, RolloutPhase::Audit);
        debug_assert!(!receipt.receipt_ref.is_empty());
        Ok(receipt)
    }

    fn verify_soak_and_waiver(
        &self,
        soak: &AuditSoakReceipt,
        waiver: Option<&crate::zero_trust::ephemeral_lease::VerifiedThresholdQuorumWitness>,
        now_secs: u64,
    ) -> core::result::Result<(), RolloutTransitionError> {
        if molten_preserves_core::identity::validate_ref(&soak.receipt_ref).is_err() {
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
        if !self.is_fresh(FreshnessWindow {
            recorded_at_secs: soak.recorded_at_secs,
            now_secs,
        }) {
            return Err(RolloutTransitionError::SoakReceiptStaleOrFuture);
        }
        if soak.unmigrated_critical_callers > 0 {
            let Some(waiver_witness) = waiver else {
                return Err(RolloutTransitionError::UnmigratedCriticalCallersRequireThresholdWaiver {
                    count: soak.unmigrated_critical_callers,
                });
            };
            if waiver_witness.action() != crate::zero_trust::ephemeral_lease::ThresholdRootAction::RolloutAuditWaiver {
                return Err(RolloutTransitionError::InvalidThresholdWaiverAction);
            }
            if waiver_witness.cohort_id() != self.policy.cohort_id
                || waiver_witness.target_generation() != self.policy.target_generation
            {
                return Err(RolloutTransitionError::ThresholdWaiverCohortOrGenerationMismatch);
            }
            if !self.is_fresh(FreshnessWindow {
                recorded_at_secs: waiver_witness.recorded_at_secs(),
                now_secs,
            }) {
                return Err(RolloutTransitionError::SoakReceiptStaleOrFuture);
            }
        }
        debug_assert_eq!(soak.cohort_id, self.policy.cohort_id);
        debug_assert!(soak.soak_duration_secs >= self.policy.min_soak_duration_secs);
        Ok(())
    }

    fn verify_break_glass_drill_binding(
        &self,
        drill: &crate::zero_trust::ephemeral_lease::VerifiedBreakGlassDrillWitness,
        now_secs: u64,
    ) -> core::result::Result<(), RolloutTransitionError> {
        if drill.cohort_id() != self.policy.cohort_id || drill.target_generation() != self.policy.target_generation {
            return Err(RolloutTransitionError::BreakGlassDrillCohortOrGenerationMismatch);
        }
        if !self.is_fresh(FreshnessWindow {
            recorded_at_secs: drill.recorded_at_secs(),
            now_secs,
        }) {
            return Err(RolloutTransitionError::BreakGlassDrillStaleOrFuture);
        }
        Ok(())
    }

    const fn is_fresh(&self, window: FreshnessWindow) -> bool {
        window.recorded_at_secs <= window.now_secs
            && window.now_secs.saturating_sub(window.recorded_at_secs) <= self.policy.max_receipt_age_secs
    }
}
