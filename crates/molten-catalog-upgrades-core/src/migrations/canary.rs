//! Pure `#![no_std]` shadow-rebased catalog live-upgrade state machine with zero active-world
//! mutation on denial and atomic auto-rollback (`r[aspen.w9.shadow_live_upgrade]`).

mod model;
#[cfg(test)]
mod tests;

use alloc::string::ToString;

pub use model::ActiveWorldHead;
pub use model::MAX_SHADOW_UPGRADE_AUDIT_ENTRIES;
pub use model::SHADOW_REBASE_UPGRADE_SCHEMA_V1;
pub use model::ShadowRebaseProposal;
pub use model::ShadowUpgradeError;
pub use model::ShadowUpgradeGatesPort;
pub use model::ShadowUpgradeReceipt;
pub use model::ShadowUpgradeState;
pub use model::VerifiedShadowGateDigests;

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

    let digests = verify_gate_digests(&state.active_world, proposal, gates)?;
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
    debug_assert_eq!(state.active_world.generation, next_generation);
    debug_assert!(state.rollback_target.is_some());
    Ok(receipt)
}

fn verify_gate_digests<G: ShadowUpgradeGatesPort>(
    active_world: &ActiveWorldHead,
    proposal: &ShadowRebaseProposal,
    gates: &mut G,
) -> Result<VerifiedShadowGateDigests, ShadowUpgradeError> {
    let policy_admission_digest = gates.verify_wasm_policy(proposal)?;
    model::validate_hex_64(
        molten_preserves_core::view::FieldLabel("policy_admission_digest"),
        &policy_admission_digest,
    )?;

    let world_verification_digest = gates.verify_world_parity(active_world, proposal)?;
    model::validate_hex_64(
        molten_preserves_core::view::FieldLabel("world_verification_digest"),
        &world_verification_digest,
    )?;

    let reliability_slo_digest = gates.verify_reliability_and_rollback(proposal)?;
    model::validate_hex_64(molten_preserves_core::view::FieldLabel("reliability_slo_digest"), &reliability_slo_digest)?;

    Ok(VerifiedShadowGateDigests {
        policy_admission_digest,
        world_verification_digest,
        reliability_slo_digest,
    })
}

/// Inputs for [`auto_rollback_on_slo_regression`].
#[derive(Clone, Copy, Debug)]
pub struct SloRegressionInput<'a> {
    pub service_id: &'a str,
    pub regression_evidence_digest: &'a str,
}

/// Atomically roll back `state.active_world` to the retained pre-upgrade [`ActiveWorldHead`] upon
/// a post-promotion `molten-reliability-model-core` SLO regression.
///
/// # Errors
/// Fails closed if no prior rollback target exists, identifier is invalid, or audit trail is full.
// r[impl aspen.w9.shadow_live_upgrade]
pub fn auto_rollback_on_slo_regression(
    state: &mut ShadowUpgradeState,
    input: SloRegressionInput<'_>,
) -> Result<ShadowUpgradeReceipt, ShadowUpgradeError> {
    model::validate_id(molten_preserves_core::view::FieldLabel("service_id"), input.service_id)?;
    model::validate_hex_64(
        molten_preserves_core::view::FieldLabel("regression_evidence_digest"),
        input.regression_evidence_digest,
    )?;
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
        service_id: input.service_id,
        from_generation: current.generation,
        to_generation: target.generation,
        from_prolly_root_digest: &current.active_prolly_root_digest,
        to_prolly_root_digest: &target.active_prolly_root_digest,
        policy_digest: input.regression_evidence_digest,
        verification_digest: input.regression_evidence_digest,
        slo_digest: input.regression_evidence_digest,
    });

    state.active_world = target;
    state.rollback_target = None;
    state.audit_trail.push(receipt.clone());
    debug_assert!(state.rollback_target.is_none());
    debug_assert_eq!(receipt.action, "auto-rollback");
    Ok(receipt)
}

fn validate_proposal(proposal: &ShadowRebaseProposal) -> Result<(), ShadowUpgradeError> {
    model::validate_id(molten_preserves_core::view::FieldLabel("service_id"), &proposal.service_id)?;
    model::validate_hex_64(
        molten_preserves_core::view::FieldLabel("base_prolly_root_digest"),
        &proposal.base_prolly_root_digest,
    )?;
    model::validate_hex_64(
        molten_preserves_core::view::FieldLabel("rebased_prolly_root_digest"),
        &proposal.rebased_prolly_root_digest,
    )?;
    model::validate_hex_64(
        molten_preserves_core::view::FieldLabel("candidate_extent_digest"),
        &proposal.candidate_extent_digest,
    )?;
    model::validate_hex_64(
        molten_preserves_core::view::FieldLabel("candidate_wasm_module_digest"),
        &proposal.candidate_wasm_module_digest,
    )?;
    model::validate_id(
        molten_preserves_core::view::FieldLabel("candidate_catalog_ref"),
        &proposal.candidate_catalog_ref,
    )?;
    model::validate_id(
        molten_preserves_core::view::FieldLabel("migration_recipe_ref"),
        &proposal.migration_recipe_ref,
    )?;
    if proposal.rollback_recipe_ref.is_empty() {
        return Err(ShadowUpgradeError::MissingRollbackRecipe);
    }
    model::validate_id(molten_preserves_core::view::FieldLabel("rollback_recipe_ref"), &proposal.rollback_recipe_ref)?;
    if proposal.test_evidence_ref.is_empty() {
        return Err(ShadowUpgradeError::MissingTestEvidence);
    }
    model::validate_id(molten_preserves_core::view::FieldLabel("test_evidence_ref"), &proposal.test_evidence_ref)?;
    debug_assert!(!proposal.rollback_recipe_ref.is_empty());
    debug_assert!(!proposal.test_evidence_ref.is_empty());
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
    debug_assert!(!receipt_ref.is_empty());
    debug_assert!(!input.action.is_empty());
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
