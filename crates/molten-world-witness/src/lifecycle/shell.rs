/// External reservation and commit are separate durable effects. Publication
/// never claims a cross-system atomic transaction.
// r[impl molten.world_witness.finalization]
pub fn advance<T: crate::provider::Transport, P: crate::provider::Ports>(
    store: &mut crate::store::Database<'_>,
    provider: &mut crate::provider::Index<T, P>,
    mut input: crate::Transition<'_>,
    authority: &mut impl crate::FreshAdmission,
) -> molten_node_host::error::Result<crate::Outcome> {
    if input.currentness.selected_profile != molten_core::world_witness::AssuranceProfile::IndependentWitnessV1 {
        return Err(crate::store::failure("independent publication requires independent-witness-v1"));
    }
    input.currentness.retained = store.retained(&input.plan.after.branch_id)?;
    let staged = super::durable::Stage::prepare(&input)?;
    input.currentness.operation_id = staged.operation_ref.clone();
    let fresh = authority.recheck(input.claim, input.plan.before.as_ref())?;
    if fresh.authority.authority_ref.as_str() != staged.authority_ref
        || authority.witness_policy_ref()? != super::durable::policy_identity(&staged.witness_policy)?
    {
        return Err(crate::store::failure("installed authority or witness policy differs from staged request"));
    }
    molten_core::world_witness::plan_stage(&molten_core::world_witness::StageInput {
        staged: staged.staged.clone(),
        authenticated: fresh.authentication_passed,
        authority: fresh.authority,
    })
    .map_err(|issue| crate::store::failure(format!("witness stage denied: {issue:?}")))?;
    match store.stage(&staged)? {
        molten_world_head::TipMutationOutcome::Stale => return Ok(crate::Outcome::Superseded),
        molten_world_head::TipMutationOutcome::Uncertain => {
            return Ok(uncertain(&staged, crate::UncertaintyPhase::Staging));
        }
        molten_world_head::TipMutationOutcome::Applied | molten_world_head::TipMutationOutcome::AlreadyApplied => {}
    }
    let reservation = match super::reserve::acquire(store, provider, &staged)? {
        Some(reservation) => reservation,
        None => return Ok(uncertain(&staged, crate::UncertaintyPhase::Reserve)),
    };
    debug_assert_eq!(
        input.currentness.selected_profile,
        molten_core::world_witness::AssuranceProfile::IndependentWitnessV1
    );
    debug_assert_eq!(input.currentness.operation_id, staged.operation_ref);
    super::effects::finalize(store, provider, authority, super::effects::Prepared {
        stage: &staged,
        claim: input.claim,
        currentness: &input.currentness,
        reservation: &reservation,
    })
}

pub(crate) fn uncertain(stage: &super::durable::Stage, phase: crate::UncertaintyPhase) -> crate::Outcome {
    crate::Outcome::Uncertain {
        operation_ref: stage.operation_ref.clone(),
        phase,
    }
}
