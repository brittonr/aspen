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
    let rolled_back = auto_rollback_on_slo_regression(&mut state, SloRegressionInput {
        service_id: "svc-ledger",
        regression_evidence_digest: &hex_fill('9'),
    })?;
    assert_eq!(rolled_back.action, "auto-rollback");
    assert_eq!(rolled_back.from_generation, 11);
    assert_eq!(rolled_back.to_generation, 10);
    assert_eq!(state.active_world, base_world());
    assert!(state.rollback_target.is_none());
    assert_eq!(state.audit_trail.len(), 2);
    Ok(())
}
