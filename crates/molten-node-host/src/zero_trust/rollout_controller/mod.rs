//! Host-side two-phase `Audit -> Enforce` Zero-Trust rollout controller (`molten-node-host`).
//!
//! Thin host shell wrapping `molten_capability_authority_core::zero_trust::ZeroTrustRolloutMachine`
//! directly — zero duplicate state machines and zero duplicate witnesses. Bridges the canonical
//! [`RolloutPhase`] into [`LocalTransportEnforcementMode`] to block legacy loopback HTTP binds
//! fail-closed once promoted to `Enforce`.
// r[impl molten.authority.two_phase_audit_to_enforce_rollout]
// r[impl molten.authority.threshold_root_and_break_glass_recovery]

mod imports {
    pub use molten_capability_authority_core::zero_trust::AuditSoakReceipt;
    pub use molten_capability_authority_core::zero_trust::LegacyMigrationAuditReceipt;
    pub use molten_capability_authority_core::zero_trust::LegacySurfaceEvaluation;
    pub use molten_capability_authority_core::zero_trust::LegacySurfaceKind;
    pub use molten_capability_authority_core::zero_trust::PromoteToEnforceRequest;
    pub use molten_capability_authority_core::zero_trust::RolloutPhase;
    pub use molten_capability_authority_core::zero_trust::RolloutRollbackAuthorization;
    pub use molten_capability_authority_core::zero_trust::RolloutTransitionError;
    pub use molten_capability_authority_core::zero_trust::RolloutTransitionReceipt;
    pub use molten_capability_authority_core::zero_trust::ZeroTrustRolloutMachine;
    pub use molten_capability_authority_core::zero_trust::ZeroTrustRolloutPolicy;
}
pub use imports::*;

/// Maximum shadow-audit migration receipts retained in memory on the host controller.
pub const MAX_HOST_SHADOW_AUDIT_RECEIPTS: usize = 1_024;

/// Host-side two-phase `Audit -> Enforce` rollout controller directly wrapping
/// [`ZeroTrustRolloutMachine`].
///
/// Always initializes in [`RolloutPhase::Audit`]; promotion to `Enforce` requires canonical
/// `molten-capability-authority-core` clean-soak / `2-of-4` waiver + verified offline Break-Glass
/// Local Recovery drill witnesses.
// r[impl molten.authority.two_phase_audit_to_enforce_rollout]
#[derive(Debug, Clone)]
pub struct ZeroTrustRolloutController {
    machine: ZeroTrustRolloutMachine,
    shadow_receipts: Vec<LegacyMigrationAuditReceipt>,
    last_transition: Option<RolloutTransitionReceipt>,
}

impl ZeroTrustRolloutController {
    /// Initialize a new host rollout controller starting strictly in [`RolloutPhase::Audit`].
    ///
    /// # Errors
    /// Returns [`RolloutTransitionError::InvalidPolicyBounds`] if policy bounds are invalid.
    pub fn new(policy: ZeroTrustRolloutPolicy) -> Result<Self, RolloutTransitionError> {
        let machine = ZeroTrustRolloutMachine::new(policy)?;
        Ok(Self {
            machine,
            shadow_receipts: Vec::new(),
            last_transition: None,
        })
    }

    #[must_use]
    pub const fn phase(&self) -> RolloutPhase {
        self.machine.phase()
    }

    #[must_use]
    pub const fn local_transport_mode(&self) -> molten_core::fabric_transport::LocalTransportEnforcementMode {
        match self.machine.phase() {
            RolloutPhase::Audit => molten_core::fabric_transport::LocalTransportEnforcementMode::Audit,
            RolloutPhase::Enforce => molten_core::fabric_transport::LocalTransportEnforcementMode::Enforce,
        }
    }

    #[must_use]
    pub const fn machine(&self) -> &ZeroTrustRolloutMachine {
        &self.machine
    }

    #[must_use]
    pub fn shadow_receipts(&self) -> &[LegacyMigrationAuditReceipt] {
        &self.shadow_receipts
    }

    #[must_use]
    pub const fn last_transition(&self) -> Option<&RolloutTransitionReceipt> {
        self.last_transition.as_ref()
    }

    /// Evaluate a legacy surface through [`ZeroTrustRolloutMachine::evaluate_legacy_surface`],
    /// recording shadow-audit receipts in `Audit` mode and denying fail-closed in `Enforce` mode.
    // r[impl molten.authority.two_phase_audit_to_enforce_rollout]
    pub fn evaluate_legacy_surface(&mut self, surface: LegacySurfaceKind, caller_ref: &str) -> LegacySurfaceEvaluation {
        let evaluation = self.machine.evaluate_legacy_surface(surface, caller_ref);
        if let LegacySurfaceEvaluation::ShadowAuditAllowed(ref receipt) = evaluation
            && self.shadow_receipts.len() < MAX_HOST_SHADOW_AUDIT_RECEIPTS
        {
            self.shadow_receipts.push(receipt.clone());
        }
        evaluation
    }

    /// Enforce local listener binding rules (`AfUnixPeerCred` vs `LoopbackHttpLegacy`) against the
    /// active rollout phase.
    ///
    /// # Errors
    /// Returns [`LocalPeerCredIssue::LoopbackHttpForbiddenInEnforce`] when legacy loopback HTTP
    /// is attempted in `Enforce` mode.
    pub const fn check_local_listener_binding(
        &self,
        binding_kind: molten_core::fabric_transport::LocalListenerBindingKind,
    ) -> Result<(), molten_core::fabric_transport::LocalPeerCredIssue> {
        molten_core::fabric_transport::validate_local_listener_binding(binding_kind, self.local_transport_mode())
    }

    /// Promote the host from `Audit` to `Enforce` strictly through
    /// [`ZeroTrustRolloutMachine::promote_to_enforce`].
    ///
    /// # Errors
    /// Returns exact [`RolloutTransitionError`] variants while preserving `Audit` mode on denial.
    // r[impl molten.authority.two_phase_audit_to_enforce_rollout]
    pub fn promote_to_enforce(
        &mut self,
        request: &PromoteToEnforceRequest<'_>,
    ) -> Result<RolloutTransitionReceipt, RolloutTransitionError> {
        let receipt = self.machine.promote_to_enforce(request)?;
        self.last_transition = Some(receipt.clone());
        Ok(receipt)
    }

    /// Execute controlled emergency rollback `Enforce -> Audit` strictly through
    /// [`ZeroTrustRolloutMachine::emergency_rollback_to_audit`].
    ///
    /// # Errors
    /// Returns exact [`RolloutTransitionError`] variants fail-closed on denial.
    // r[impl molten.authority.two_phase_audit_to_enforce_rollout]
    pub fn emergency_rollback_to_audit(
        &mut self,
        authorization: RolloutRollbackAuthorization<'_>,
        now_secs: u64,
    ) -> Result<RolloutTransitionReceipt, RolloutTransitionError> {
        let receipt = self.machine.emergency_rollback_to_audit(authorization, now_secs)?;
        self.last_transition = Some(receipt.clone());
        Ok(receipt)
    }
}
