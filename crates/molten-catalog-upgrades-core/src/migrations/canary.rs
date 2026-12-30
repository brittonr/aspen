//! Pure `#![no_std]` shadow-rebased catalog live-upgrade state machine with zero active-world
//! mutation on denial and atomic auto-rollback (`r[aspen.w9.shadow_live_upgrade]`).

use alloc::string::ToString;

/// Canonical schema identifier for shadow-rebased catalog upgrade receipts.
pub const SHADOW_REBASE_UPGRADE_SCHEMA_V1: &str = "aspen.shadow-rebase-upgrade.v1";

/// Maximum audit receipts retained inside one [`ShadowUpgradeState`].
pub const MAX_SHADOW_UPGRADE_AUDIT_ENTRIES: usize = 256;

const MAX_ID_BYTES: usize = 128;
const BLAKE3_HEX_LEN: usize = 64;

/// Exact typed fail-closed errors for shadow-rebased live upgrades.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ShadowUpgradeError {
    InvalidIdentifier {
        field: &'static str,
        value: alloc::string::String,
    },
    InvalidDigest {
        field: &'static str,
        value: alloc::string::String,
    },
    MissingRollbackRecipe,
    MissingTestEvidence,
    BaseWorldGenerationMismatch {
        active_generation: u64,
        proposed_base_generation: u64,
    },
    BaseProllyRootMismatch {
        active_prolly_root: alloc::string::String,
        proposed_base_prolly_root: alloc::string::String,
    },
    PolicyDenied,
    VerificationDenied,
    ReliabilitySloRegressed,
    RollbackUnverified,
    AuditTrailFull {
        max: usize,
    },
    NoPriorWorldForRollback,
}

impl core::fmt::Display for ShadowUpgradeError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::InvalidIdentifier { field, value } => write!(f, "invalid {field} '{value}'"),
            Self::InvalidDigest { field, value } => {
                write!(f, "{field} must be a 64-char lowercase hex BLAKE3 digest, got '{value}'")
            }
            Self::MissingRollbackRecipe => {
                write!(f, "shadow upgrade proposal requires an explicit rollback recipe ref")
            }
            Self::MissingTestEvidence => write!(f, "shadow upgrade proposal requires an explicit test-evidence ref"),
            Self::BaseWorldGenerationMismatch {
                active_generation,
                proposed_base_generation,
            } => write!(
                f,
                "shadow rebase base generation {proposed_base_generation} does not match active generation {active_generation}"
            ),
            Self::BaseProllyRootMismatch {
                active_prolly_root,
                proposed_base_prolly_root,
            } => write!(
                f,
                "shadow rebase base Prolly root {proposed_base_prolly_root} does not match active {active_prolly_root}"
            ),
            Self::PolicyDenied => write!(f, "molten-wasm-policy-core denied shadow upgrade promotion"),
            Self::VerificationDenied => write!(f, "molten-world-verification denied shadow upgrade promotion"),
            Self::ReliabilitySloRegressed => write!(f, "molten-reliability-model-core SLO gate denied promotion"),
            Self::RollbackUnverified => write!(f, "shadow rollback drill was not verified before promotion"),
            Self::AuditTrailFull { max } => write!(f, "shadow upgrade audit trail reached bound {max}"),
            Self::NoPriorWorldForRollback => write!(f, "no prior world head is retained for automatic rollback"),
        }
    }
}

impl core::error::Error for ShadowUpgradeError {}

/// Immutable snapshot of the active running world head.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ActiveWorldHead {
    pub world_id: alloc::string::String,
    pub generation: u64,
    pub active_prolly_root_digest: alloc::string::String,
    pub active_extent_digest: alloc::string::String,
    pub active_wasm_module_digest: alloc::string::String,
    pub active_catalog_ref: alloc::string::String,
}

impl ActiveWorldHead {
    /// Validate active world head fields fail-closed.
    ///
    /// # Errors
    /// Returns [`ShadowUpgradeError`] on invalid identifier or BLAKE3 digest.
    pub fn validate(&self) -> Result<(), ShadowUpgradeError> {
        validate_id("world_id", &self.world_id)?;
        validate_hex_64("active_prolly_root_digest", &self.active_prolly_root_digest)?;
        validate_hex_64("active_extent_digest", &self.active_extent_digest)?;
        validate_hex_64("active_wasm_module_digest", &self.active_wasm_module_digest)?;
        validate_id("active_catalog_ref", &self.active_catalog_ref)?;
        Ok(())
    }
}

/// Shadow-rebased live upgrade proposal submitted to independent policy, verification, and SLO
/// gates via [`ShadowUpgradeGatesPort`].
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ShadowRebaseProposal {
    pub service_id: alloc::string::String,
    pub base_world_generation: u64,
    pub base_prolly_root_digest: alloc::string::String,
    pub rebased_prolly_root_digest: alloc::string::String,
    pub candidate_extent_digest: alloc::string::String,
    pub candidate_wasm_module_digest: alloc::string::String,
    pub candidate_catalog_ref: alloc::string::String,
    pub migration_recipe_ref: alloc::string::String,
    pub rollback_recipe_ref: alloc::string::String,
    pub test_evidence_ref: alloc::string::String,
}

/// Verified gate digests returned by [`ShadowUpgradeGatesPort`] after independent checks pass.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct VerifiedShadowGateDigests {
    pub policy_admission_digest: alloc::string::String,
    pub world_verification_digest: alloc::string::String,
    pub reliability_slo_digest: alloc::string::String,
}

/// Explicit independent verification port for shadow live-upgrade promotion gates.
///
/// Prevents callers from self-asserting boolean admission flags: every promotion must independently
/// pass Wasm policy admission, shadow-world verification, reliability SLO evaluation, and rollback
/// drill verification before `ShadowUpgradeState` may advance.
pub trait ShadowUpgradeGatesPort {
    /// Verify `molten-wasm-policy-core` admission for `proposal` and return its BLAKE3 receipt
    /// digest.
    ///
    /// # Errors
    /// Fails closed with [`ShadowUpgradeError::PolicyDenied`].
    fn verify_wasm_policy(
        &mut self,
        proposal: &ShadowRebaseProposal,
    ) -> Result<alloc::string::String, ShadowUpgradeError>;

    /// Verify `molten-world-verification` parity for `proposal` and return its BLAKE3 receipt
    /// digest.
    ///
    /// # Errors
    /// Fails closed with [`ShadowUpgradeError::VerificationDenied`].
    fn verify_world_parity(
        &mut self,
        active: &ActiveWorldHead,
        proposal: &ShadowRebaseProposal,
    ) -> Result<alloc::string::String, ShadowUpgradeError>;

    /// Verify `molten-reliability-model-core` SLO + rollback drill and return its BLAKE3 receipt
    /// digest.
    ///
    /// # Errors
    /// Fails closed with [`ShadowUpgradeError::ReliabilitySloRegressed`] or
    /// [`ShadowUpgradeError::RollbackUnverified`].
    fn verify_reliability_and_rollback(
        &mut self,
        proposal: &ShadowRebaseProposal,
    ) -> Result<alloc::string::String, ShadowUpgradeError>;
}

/// Canonical receipt recording either an atomic promotion or an automatic SLO rollback.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ShadowUpgradeReceipt {
    pub schema: alloc::string::String,
    pub action: alloc::string::String,
    pub world_id: alloc::string::String,
    pub service_id: alloc::string::String,
    pub from_generation: u64,
    pub to_generation: u64,
    pub from_prolly_root_digest: alloc::string::String,
    pub to_prolly_root_digest: alloc::string::String,
    pub receipt_ref: alloc::string::String,
}

/// Bounded state machine holding the active running world head and rollback snapshot.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ShadowUpgradeState {
    pub active_world: ActiveWorldHead,
    pub rollback_target: Option<ActiveWorldHead>,
    pub audit_trail: alloc::vec::Vec<ShadowUpgradeReceipt>,
}

impl ShadowUpgradeState {
    /// Initialize a shadow-upgrade coordinator state from a validated active world head.
    ///
    /// # Errors
    /// Fails closed if `active_world` has invalid fields.
    pub fn new(active_world: ActiveWorldHead) -> Result<Self, ShadowUpgradeError> {
        active_world.validate()?;
        Ok(Self {
            active_world,
            rollback_target: None,
            audit_trail: alloc::vec::Vec::new(),
        })
    }
}

/// Atomically promote a verified shadow-rebased upgrade into `state.active_world`.
///
/// **No-mutation boundary**: Every structural, causal, rollback-ref, policy, verification, and
/// reliability-SLO check completes through `gates` BEFORE `state` is modified. Any denial returns
/// the exact typed [`ShadowUpgradeError`] with ZERO active-world or audit-trail mutation.
///
/// # Errors
/// Returns exact [`ShadowUpgradeError`] variants on any validation or gate denial.
// r[impl aspen.w9.shadow_live_upgrade]
pub fn try_promote_shadow_rebase<G: ShadowUpgradeGatesPort>(
    state: &mut ShadowUpgradeState,
    proposal: &ShadowRebaseProposal,
    gates: &mut G,
) -> Result<ShadowUpgradeReceipt, ShadowUpgradeError> {
    state.active_world.validate()?;
    validate_proposal(proposal)?;

    if proposal.base_world_generation != state.active_world.generation {
        return Err(ShadowUpgradeError::BaseWorldGenerationMismatch {
            active_generation: state.active_world.generation,
            proposed_base_generation: proposal.base_world_generation,
        });
    }
    if proposal.base_prolly_root_digest != state.active_world.active_prolly_root_digest {
        return Err(ShadowUpgradeError::BaseProllyRootMismatch {
            active_prolly_root: state.active_world.active_prolly_root_digest.clone(),
            proposed_base_prolly_root: proposal.base_prolly_root_digest.clone(),
        });
    }
    if state.audit_trail.len() >= MAX_SHADOW_UPGRADE_AUDIT_ENTRIES {
        return Err(ShadowUpgradeError::AuditTrailFull {
            max: MAX_SHADOW_UPGRADE_AUDIT_ENTRIES,
        });
    }

    let policy_admission_digest = gates.verify_wasm_policy(proposal)?;
    validate_hex_64("policy_admission_digest", &policy_admission_digest)?;

    let world_verification_digest = gates.verify_world_parity(&state.active_world, proposal)?;
    validate_hex_64("world_verification_digest", &world_verification_digest)?;

    let reliability_slo_digest = gates.verify_reliability_and_rollback(proposal)?;
    validate_hex_64("reliability_slo_digest", &reliability_slo_digest)?;

    let digests = VerifiedShadowGateDigests {
        policy_admission_digest,
        world_verification_digest,
        reliability_slo_digest,
    };

    let prior = state.active_world.clone();
    let next_generation = prior.generation.saturating_add(1);
    let receipt = build_receipt(ReceiptInput {
        action: "promote",
        world_id: &prior.world_id,
        service_id: &proposal.service_id,
        from_generation: prior.generation,
        to_generation: next_generation,
        from_prolly_root_digest: &prior.active_prolly_root_digest,
        to_prolly_root_digest: &proposal.rebased_prolly_root_digest,
        policy_digest: &digests.policy_admission_digest,
        verification_digest: &digests.world_verification_digest,
        slo_digest: &digests.reliability_slo_digest,
    });

    // All independent gates and canonical receipt encoding succeeded: perform atomic commit.
    state.rollback_target = Some(prior);
    state.active_world = ActiveWorldHead {
        world_id: state.active_world.world_id.clone(),
        generation: next_generation,
        active_prolly_root_digest: proposal.rebased_prolly_root_digest.clone(),
        active_extent_digest: proposal.candidate_extent_digest.clone(),
        active_wasm_module_digest: proposal.candidate_wasm_module_digest.clone(),
        active_catalog_ref: proposal.candidate_catalog_ref.clone(),
    };
    state.audit_trail.push(receipt.clone());
    Ok(receipt)
}

/// Atomically roll back `state.active_world` to the retained pre-upgrade [`ActiveWorldHead`] upon
/// a post-promotion `molten-reliability-model-core` SLO regression.
///
/// # Errors
/// Fails closed if no prior rollback target exists, identifier is invalid, or audit trail is full.
// r[impl aspen.w9.shadow_live_upgrade]
pub fn auto_rollback_on_slo_regression(
    state: &mut ShadowUpgradeState,
    service_id: &str,
    regression_evidence_digest: &str,
) -> Result<ShadowUpgradeReceipt, ShadowUpgradeError> {
    validate_id("service_id", service_id)?;
    validate_hex_64("regression_evidence_digest", regression_evidence_digest)?;
    let Some(target) = state.rollback_target.clone() else {
        return Err(ShadowUpgradeError::NoPriorWorldForRollback);
    };
    target.validate()?;
    if state.audit_trail.len() >= MAX_SHADOW_UPGRADE_AUDIT_ENTRIES {
        return Err(ShadowUpgradeError::AuditTrailFull {
            max: MAX_SHADOW_UPGRADE_AUDIT_ENTRIES,
        });
    }

    let current = state.active_world.clone();
    let receipt = build_receipt(ReceiptInput {
        action: "auto-rollback",
        world_id: &current.world_id,
        service_id,
        from_generation: current.generation,
        to_generation: target.generation,
        from_prolly_root_digest: &current.active_prolly_root_digest,
        to_prolly_root_digest: &target.active_prolly_root_digest,
        policy_digest: regression_evidence_digest,
        verification_digest: regression_evidence_digest,
        slo_digest: regression_evidence_digest,
    });

    state.active_world = target;
    state.rollback_target = None;
    state.audit_trail.push(receipt.clone());
    Ok(receipt)
}

fn validate_proposal(proposal: &ShadowRebaseProposal) -> Result<(), ShadowUpgradeError> {
    validate_id("service_id", &proposal.service_id)?;
    validate_hex_64("base_prolly_root_digest", &proposal.base_prolly_root_digest)?;
    validate_hex_64("rebased_prolly_root_digest", &proposal.rebased_prolly_root_digest)?;
    validate_hex_64("candidate_extent_digest", &proposal.candidate_extent_digest)?;
    validate_hex_64("candidate_wasm_module_digest", &proposal.candidate_wasm_module_digest)?;
    validate_id("candidate_catalog_ref", &proposal.candidate_catalog_ref)?;
    validate_id("migration_recipe_ref", &proposal.migration_recipe_ref)?;
    if proposal.rollback_recipe_ref.is_empty() {
        return Err(ShadowUpgradeError::MissingRollbackRecipe);
    }
    validate_id("rollback_recipe_ref", &proposal.rollback_recipe_ref)?;
    if proposal.test_evidence_ref.is_empty() {
        return Err(ShadowUpgradeError::MissingTestEvidence);
    }
    validate_id("test_evidence_ref", &proposal.test_evidence_ref)?;
    Ok(())
}

struct ReceiptInput<'a> {
    action: &'a str,
    world_id: &'a str,
    service_id: &'a str,
    from_generation: u64,
    to_generation: u64,
    from_prolly_root_digest: &'a str,
    to_prolly_root_digest: &'a str,
    policy_digest: &'a str,
    verification_digest: &'a str,
    slo_digest: &'a str,
}

fn build_receipt(input: ReceiptInput<'_>) -> ShadowUpgradeReceipt {
    let value = molten_preserves_core::build::record(SHADOW_REBASE_UPGRADE_SCHEMA_V1, alloc::vec![
        molten_preserves_core::build::string(input.action),
        molten_preserves_core::build::string(input.world_id),
        molten_preserves_core::build::string(input.service_id),
        molten_preserves_core::model::PackedValue::SignedInteger(i128::from(input.from_generation).into()),
        molten_preserves_core::model::PackedValue::SignedInteger(i128::from(input.to_generation).into()),
        molten_preserves_core::build::string(input.from_prolly_root_digest),
        molten_preserves_core::build::string(input.to_prolly_root_digest),
        molten_preserves_core::build::string(input.policy_digest),
        molten_preserves_core::build::string(input.verification_digest),
        molten_preserves_core::build::string(input.slo_digest),
    ]);
    let receipt_ref = molten_preserves_core::build::canonical_hash(&value);
    ShadowUpgradeReceipt {
        schema: SHADOW_REBASE_UPGRADE_SCHEMA_V1.to_string(),
        action: input.action.to_string(),
        world_id: input.world_id.to_string(),
        service_id: input.service_id.to_string(),
        from_generation: input.from_generation,
        to_generation: input.to_generation,
        from_prolly_root_digest: input.from_prolly_root_digest.to_string(),
        to_prolly_root_digest: input.to_prolly_root_digest.to_string(),
        receipt_ref,
    }
}

fn validate_hex_64(field: &'static str, value: &str) -> Result<(), ShadowUpgradeError> {
    let is_valid =
        value.len() == BLAKE3_HEX_LEN && value.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
    if !is_valid {
        return Err(ShadowUpgradeError::InvalidDigest {
            field,
            value: value.to_string(),
        });
    }
    Ok(())
}

fn validate_id(field: &'static str, value: &str) -> Result<(), ShadowUpgradeError> {
    let is_valid = !value.is_empty()
        && value.len() <= MAX_ID_BYTES
        && value.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b':' | b'/'));
    if !is_valid {
        return Err(ShadowUpgradeError::InvalidIdentifier {
            field,
            value: value.to_string(),
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex_fill(ch: char) -> alloc::string::String {
        core::iter::repeat_n(ch, 64).collect()
    }

    #[derive(Clone, Copy)]
    enum StubGateOutcome {
        AdmitAll,
        DenyPolicy,
        DenyVerification,
        DenyReliability,
        DenyRollback,
    }

    struct StubGates(StubGateOutcome);

    impl ShadowUpgradeGatesPort for StubGates {
        fn verify_wasm_policy(
            &mut self,
            _proposal: &ShadowRebaseProposal,
        ) -> Result<alloc::string::String, ShadowUpgradeError> {
            match self.0 {
                StubGateOutcome::DenyPolicy => Err(ShadowUpgradeError::PolicyDenied),
                _ => Ok(hex_fill('1')),
            }
        }

        fn verify_world_parity(
            &mut self,
            _active: &ActiveWorldHead,
            _proposal: &ShadowRebaseProposal,
        ) -> Result<alloc::string::String, ShadowUpgradeError> {
            match self.0 {
                StubGateOutcome::DenyVerification => Err(ShadowUpgradeError::VerificationDenied),
                _ => Ok(hex_fill('2')),
            }
        }

        fn verify_reliability_and_rollback(
            &mut self,
            _proposal: &ShadowRebaseProposal,
        ) -> Result<alloc::string::String, ShadowUpgradeError> {
            match self.0 {
                StubGateOutcome::DenyReliability => Err(ShadowUpgradeError::ReliabilitySloRegressed),
                StubGateOutcome::DenyRollback => Err(ShadowUpgradeError::RollbackUnverified),
                _ => Ok(hex_fill('3')),
            }
        }
    }

    fn base_world() -> ActiveWorldHead {
        ActiveWorldHead {
            world_id: "world-prod-1".into(),
            generation: 10,
            active_prolly_root_digest: hex_fill('a'),
            active_extent_digest: hex_fill('b'),
            active_wasm_module_digest: hex_fill('c'),
            active_catalog_ref: "catalog/svc:v1".into(),
        }
    }

    fn valid_proposal() -> ShadowRebaseProposal {
        ShadowRebaseProposal {
            service_id: "svc-ledger".into(),
            base_world_generation: 10,
            base_prolly_root_digest: hex_fill('a'),
            rebased_prolly_root_digest: hex_fill('d'),
            candidate_extent_digest: hex_fill('e'),
            candidate_wasm_module_digest: hex_fill('f'),
            candidate_catalog_ref: "catalog/svc:v2".into(),
            migration_recipe_ref: "storage-migration-recipe-v1:10-to-11".into(),
            rollback_recipe_ref: "storage-migration-rollback-v1:11-to-10".into(),
            test_evidence_ref: "shadow-replay-evidence:11".into(),
        }
    }

    #[test]
    // r[verify aspen.w9.shadow_live_upgrade]
    fn denial_causes_zero_active_world_mutation_and_approved_promotion_supports_auto_rollback()
    -> Result<(), ShadowUpgradeError> {
        let mut state = ShadowUpgradeState::new(base_world())?;
        let snapshot_before = state.clone();
        let proposal = valid_proposal();

        // 1. Policy denial -> zero mutation.
        assert_eq!(
            try_promote_shadow_rebase(&mut state, &proposal, &mut StubGates(StubGateOutcome::DenyPolicy)),
            Err(ShadowUpgradeError::PolicyDenied)
        );
        assert_eq!(state, snapshot_before);

        // 2. World verification denial -> zero mutation.
        assert_eq!(
            try_promote_shadow_rebase(&mut state, &proposal, &mut StubGates(StubGateOutcome::DenyVerification)),
            Err(ShadowUpgradeError::VerificationDenied)
        );
        assert_eq!(state, snapshot_before);

        // 3. Reliability SLO denial -> zero mutation.
        assert_eq!(
            try_promote_shadow_rebase(&mut state, &proposal, &mut StubGates(StubGateOutcome::DenyReliability)),
            Err(ShadowUpgradeError::ReliabilitySloRegressed)
        );
        assert_eq!(state, snapshot_before);

        // 4. Unverified rollback -> zero mutation.
        assert_eq!(
            try_promote_shadow_rebase(&mut state, &proposal, &mut StubGates(StubGateOutcome::DenyRollback)),
            Err(ShadowUpgradeError::RollbackUnverified)
        );
        assert_eq!(state, snapshot_before);

        // 5. Missing rollback recipe ref -> zero mutation.
        let mut p_no_rb = proposal.clone();
        p_no_rb.rollback_recipe_ref.clear();
        assert_eq!(
            try_promote_shadow_rebase(&mut state, &p_no_rb, &mut StubGates(StubGateOutcome::AdmitAll)),
            Err(ShadowUpgradeError::MissingRollbackRecipe)
        );
        assert_eq!(state, snapshot_before);

        // 6. All gates pass -> atomic promotion advances generation 10 -> 11.
        let promoted = try_promote_shadow_rebase(&mut state, &proposal, &mut StubGates(StubGateOutcome::AdmitAll))?;
        assert_eq!(promoted.action, "promote");
        assert_eq!(promoted.from_generation, 10);
        assert_eq!(promoted.to_generation, 11);
        assert_eq!(state.active_world.generation, 11);
        assert_eq!(state.active_world.active_prolly_root_digest, hex_fill('d'));
        assert_eq!(state.audit_trail.len(), 1);

        // 7. Post-promotion SLO regression triggers automatic atomic rollback to generation 10.
        let rolled_back = auto_rollback_on_slo_regression(&mut state, "svc-ledger", &hex_fill('9'))?;
        assert_eq!(rolled_back.action, "auto-rollback");
        assert_eq!(rolled_back.from_generation, 11);
        assert_eq!(rolled_back.to_generation, 10);
        assert_eq!(state.active_world, base_world());
        assert!(state.rollback_target.is_none());
        assert_eq!(state.audit_trail.len(), 2);
        Ok(())
    }
}
