use super::ports::ExtentAdmissionPort;
use super::ports::ReliabilitySloPort;
use super::ports::SpaceWasmShadowPort;
use super::ports::WasmPolicyPort;
use super::ports::WorldParityVerificationPort;

/// Coordinator owning the active world head, rollback snapshot, and bounded canonical receipt log.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ShadowUpgradeCoordinator {
    active_world: super::types::ActiveStateSnapshot,
    rollback_snapshot: Option<super::types::ActiveStateSnapshot>,
    receipts: Vec<super::types::ShadowUpgradeGateReceipt>,
}

/// Explicit typed ports required by [`ShadowUpgradeCoordinator::execute_shadow_upgrade`].
pub struct ShadowUpgradePorts<'a, EX, WP, SW, WV, RS> {
    pub extent: &'a mut EX,
    pub wasm_policy: &'a mut WP,
    pub spacewasm: &'a mut SW,
    pub verification: &'a mut WV,
    pub reliability: &'a mut RS,
}

impl ShadowUpgradeCoordinator {
    /// Create a coordinator anchored at a validated live `ActiveStateSnapshot`.
    ///
    /// # Errors
    /// Fails closed if `active_world` contains invalid identifiers or BLAKE3 digests.
    pub fn new(active_world: super::types::ActiveStateSnapshot) -> Result<Self, super::types::ShadowUpgradeGateError> {
        active_world.validate()?;
        Ok(Self {
            active_world,
            rollback_snapshot: None,
            receipts: Vec::new(),
        })
    }

    #[must_use]
    pub const fn active_world(&self) -> &super::types::ActiveStateSnapshot {
        &self.active_world
    }

    #[must_use]
    pub const fn rollback_snapshot(&self) -> Option<&super::types::ActiveStateSnapshot> {
        self.rollback_snapshot.as_ref()
    }

    #[must_use]
    pub fn receipts(&self) -> &[super::types::ShadowUpgradeGateReceipt] {
        &self.receipts
    }

    /// Execute the full 5-gate shadow-rebased live upgrade pipeline and atomically promote on
    /// unanimous admission.
    ///
    /// If ANY validation check or port denies, returns the exact `ShadowUpgradeGateError` and
    /// guarantees `self.active_world` and `self.receipts` remain bit-for-bit unchanged.
    ///
    /// # Errors
    /// Returns `ShadowUpgradeGateError` on any validation, extent, Wasm policy, shadow rebase,
    /// world verification, reliability SLO, or bound failure.
    // r[impl aspen.w9.shadow_live_upgrade]
    pub fn execute_shadow_upgrade<EX, WP, SW, WV, RS>(
        &mut self,
        candidate: &super::types::ShadowUpgradeCandidate,
        ports: ShadowUpgradePorts<'_, EX, WP, SW, WV, RS>,
    ) -> Result<super::types::ShadowUpgradeGateReceipt, super::types::ShadowUpgradeGateError>
    where
        EX: ExtentAdmissionPort,
        WP: WasmPolicyPort,
        SW: SpaceWasmShadowPort,
        WV: WorldParityVerificationPort,
        RS: ReliabilitySloPort,
    {
        self.validate_upgrade_preconditions(candidate)?;

        let extent_receipt_digest = ports.extent.admit_extent(candidate)?;
        super::sealing::validate_hex_64(super::sealing::NamedField {
            field: "extent_receipt_digest",
            value: &extent_receipt_digest,
        })?;

        let wasm_policy_receipt_digest = ports.wasm_policy.admit_wasm_policy(candidate)?;
        super::sealing::validate_hex_64(super::sealing::NamedField {
            field: "wasm_policy_receipt_digest",
            value: &wasm_policy_receipt_digest,
        })?;

        let rebased = ports.spacewasm.rebase_in_shadow(&self.active_world, candidate)?;
        super::sealing::validate_hex_64(super::sealing::NamedField {
            field: "rebased_prolly_root_digest",
            value: &rebased.rebased_prolly_root_digest,
        })?;
        super::sealing::validate_hex_64(super::sealing::NamedField {
            field: "shadow_receipt_digest",
            value: &rebased.shadow_receipt_digest,
        })?;

        let world_verification_digest =
            ports.verification.verify_shadow_world(&self.active_world, candidate, &rebased)?;
        super::sealing::validate_hex_64(super::sealing::NamedField {
            field: "world_verification_digest",
            value: &world_verification_digest,
        })?;

        let reliability_slo_digest = ports.reliability.evaluate_slo(candidate, &rebased)?;
        super::sealing::validate_hex_64(super::sealing::NamedField {
            field: "reliability_slo_digest",
            value: &reliability_slo_digest,
        })?;

        let prior = self.active_world.clone();
        let next_generation = prior.generation.saturating_add(1);
        let receipt = super::sealing::seal_gate_record(super::sealing::GateRecordInput {
            action: "promote",
            world_id: &prior.world_id,
            service_id: &candidate.service_id,
            from_generation: prior.generation,
            to_generation: next_generation,
            from_prolly_root_digest: &prior.prolly_root_digest,
            to_prolly_root_digest: &rebased.rebased_prolly_root_digest,
            extent_receipt_digest: &extent_receipt_digest,
            wasm_policy_receipt_digest: &wasm_policy_receipt_digest,
            shadow_rebase_receipt_digest: &rebased.shadow_receipt_digest,
            world_verification_digest: &world_verification_digest,
            reliability_slo_digest: &reliability_slo_digest,
        })?;

        self.rollback_snapshot = Some(prior);
        self.active_world = super::types::ActiveStateSnapshot {
            world_id: self.active_world.world_id.clone(),
            generation: next_generation,
            prolly_root_digest: rebased.rebased_prolly_root_digest,
            executable_extent_digest: candidate.candidate_extent_digest.clone(),
            spacewasm_module_digest: candidate.candidate_wasm_module_digest.clone(),
            catalog_ref: candidate.candidate_catalog_ref.clone(),
        };
        self.receipts.push(receipt.clone());
        debug_assert_eq!(self.active_world.generation, next_generation);
        debug_assert!(self.rollback_snapshot.is_some());
        Ok(receipt)
    }

    fn validate_upgrade_preconditions(
        &self,
        candidate: &super::types::ShadowUpgradeCandidate,
    ) -> Result<(), super::types::ShadowUpgradeGateError> {
        self.active_world.validate()?;
        super::sealing::validate_candidate(candidate)?;
        if candidate.base_world_generation != self.active_world.generation {
            return Err(super::types::ShadowUpgradeGateError::BaseWorldGenerationMismatch {
                active_generation: self.active_world.generation,
                candidate_base_generation: candidate.base_world_generation,
            });
        }
        if candidate.base_prolly_root_digest != self.active_world.prolly_root_digest {
            return Err(super::types::ShadowUpgradeGateError::BaseProllyRootMismatch {
                active_prolly_root: self.active_world.prolly_root_digest.clone(),
                candidate_base_prolly_root: candidate.base_prolly_root_digest.clone(),
            });
        }
        if self.receipts.len() >= super::MAX_SHADOW_UPGRADE_RECEIPTS {
            return Err(super::types::ShadowUpgradeGateError::ReceiptLimitExceeded {
                max: super::MAX_SHADOW_UPGRADE_RECEIPTS,
            });
        }
        debug_assert_eq!(candidate.base_world_generation, self.active_world.generation);
        debug_assert!(self.receipts.len() < super::MAX_SHADOW_UPGRADE_RECEIPTS);
        Ok(())
    }

    /// Evaluate post-promotion reliability SLO telemetry; if `reliability_port` denies (SLO
    /// regression), atomically roll back `self.active_world` to the retained pre-upgrade snapshot
    /// and return the canonical rollback receipt.
    ///
    /// Returns `Ok(None)` when the post-promotion SLO check remains healthy.
    ///
    /// # Errors
    /// Fails closed if rollback is triggered without a retained pre-upgrade snapshot or receipt
    /// storage is full.
    // r[impl aspen.w9.shadow_live_upgrade]
    pub fn evaluate_post_promotion_slo_or_rollback<RS>(
        &mut self,
        candidate: &super::types::ShadowUpgradeCandidate,
        rebased: &super::types::ShadowRebaseOutcome,
        reliability_port: &mut RS,
    ) -> Result<Option<super::types::ShadowUpgradeGateReceipt>, super::types::ShadowUpgradeGateError>
    where
        RS: ReliabilitySloPort,
    {
        if reliability_port.evaluate_slo(candidate, rebased).is_ok() {
            return Ok(None);
        }

        let Some(target) = self.rollback_snapshot.clone() else {
            return Err(super::types::ShadowUpgradeGateError::NoRollbackSnapshotAvailable);
        };
        target.validate()?;
        if self.receipts.len() >= super::MAX_SHADOW_UPGRADE_RECEIPTS {
            return Err(super::types::ShadowUpgradeGateError::ReceiptLimitExceeded {
                max: super::MAX_SHADOW_UPGRADE_RECEIPTS,
            });
        }

        let current = self.active_world.clone();
        let regression_digest = blake3::hash(
            format!("slo-regression:{}:{}:{}", current.world_id, candidate.service_id, current.generation).as_bytes(),
        )
        .to_hex()
        .to_string();

        let receipt = super::sealing::seal_gate_record(super::sealing::GateRecordInput {
            action: "auto-rollback",
            world_id: &current.world_id,
            service_id: &candidate.service_id,
            from_generation: current.generation,
            to_generation: target.generation,
            from_prolly_root_digest: &current.prolly_root_digest,
            to_prolly_root_digest: &target.prolly_root_digest,
            extent_receipt_digest: &target.executable_extent_digest,
            wasm_policy_receipt_digest: &regression_digest,
            shadow_rebase_receipt_digest: &rebased.shadow_receipt_digest,
            world_verification_digest: &regression_digest,
            reliability_slo_digest: &regression_digest,
        })?;

        self.active_world = target;
        self.rollback_snapshot = None;
        self.receipts.push(receipt.clone());
        debug_assert!(self.rollback_snapshot.is_none());
        debug_assert_eq!(self.active_world.generation, receipt.to_generation);
        Ok(Some(receipt))
    }
}
