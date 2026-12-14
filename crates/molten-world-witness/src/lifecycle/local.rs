/// The local profile fences stale generations only while local state is intact.
pub fn advance_generation(
    store: &mut crate::store::Database<'_>,
    mut input: crate::Transition<'_>,
    authority: &mut impl crate::FreshAdmission,
) -> molten_node_host::error::Result<crate::Outcome> {
    if input.currentness.selected_profile != molten_core::world_witness::AssuranceProfile::LocalGenerationV1 {
        return Err(crate::store::failure("local publication requires local-generation-v1"));
    }
    input.currentness.retained = store.retained_local(&input.plan.after.branch_id)?;
    let staged = super::durable::Stage::prepare(&input)?;
    input.currentness.operation_id = staged.operation_ref.clone();
    input.currentness.subject = molten_core::world_witness::subject(&staged.staged);
    if authority.witness_policy_ref()? != super::durable::policy_identity(&staged.witness_policy)? {
        return Err(crate::store::failure("installed policy does not admit local assurance"));
    }
    let fresh = authority.recheck(input.claim, input.plan.before.as_ref())?;
    molten_core::world_witness::plan_stage(&molten_core::world_witness::StageInput {
        staged: staged.staged.clone(),
        authenticated: fresh.authentication_passed,
        authority: fresh.authority,
    })
    .map_err(|issue| crate::store::failure(format!("local stage denied: {issue:?}")))?;
    molten_core::world_witness::validate_currentness(&input.currentness)
        .map_err(|issue| crate::store::failure(format!("local currentness denied: {issue:?}")))?;
    match store.stage(&staged)? {
        molten_world_head::WorldHeadMutationOutcome::Stale => return Ok(crate::Outcome::Superseded),
        molten_world_head::WorldHeadMutationOutcome::Uncertain => {
            return Ok(super::shell::uncertain(&staged, crate::WitnessUncertainty::Staging));
        }
        molten_world_head::WorldHeadMutationOutcome::Applied
        | molten_world_head::WorldHeadMutationOutcome::AlreadyApplied => {}
    }
    publish(store, &staged, &input, authority)
}

fn publish(
    store: &mut crate::store::Database<'_>,
    staged: &super::durable::Stage,
    input: &crate::Transition<'_>,
    authority: &mut impl crate::FreshAdmission,
) -> molten_node_host::error::Result<crate::Outcome> {
    let receipt = staged.receipt(None, crate::records::RoleDecision::Admitted)?;
    let reference = crate::records::receipt::identity(&receipt)?;
    let mut recheck = Recheck {
        authority,
        template: &input.currentness,
    };
    let outcome = store.finalize(
        crate::store::FinalizeInput {
            stage: staged,
            claim: input.claim,
        },
        &mut recheck,
    )?;
    Ok(match outcome {
        molten_world_head::WorldHeadMutationOutcome::Applied => crate::Outcome::Committed { receipt_ref: reference },
        molten_world_head::WorldHeadMutationOutcome::AlreadyApplied => crate::Outcome::AlreadyComplete,
        molten_world_head::WorldHeadMutationOutcome::Stale => crate::Outcome::Superseded,
        molten_world_head::WorldHeadMutationOutcome::Uncertain => {
            super::shell::uncertain(staged, crate::WitnessUncertainty::LocalCommit)
        }
    })
}

struct Recheck<'a, A> {
    authority: &'a mut A,
    template: &'a molten_core::world_witness::CurrentnessInput,
}

impl<A: crate::FreshAdmission> crate::WitnessRecheck for Recheck<'_, A> {
    fn recheck(
        &mut self,
        claim: &molten_world_head::CanonicalWorldHeadClaim,
        observed: Option<&molten_core::world_head::WorldHeadState>,
        retained: molten_core::world_witness::RetainedWitnessState,
    ) -> molten_node_host::error::Result<(
        molten_world_head::WorldHeadFreshAdmission,
        molten_core::world_witness::CurrentnessInput,
    )> {
        if self.authority.witness_policy_ref()? != super::durable::policy_identity(&self.template.policy)? {
            return Err(crate::store::failure("installed witness policy changed before local CAS"));
        }
        let fresh = self.authority.recheck(claim, observed)?;
        let mut currentness = self.template.clone();
        currentness.retained = retained;
        currentness.local_generation = observed.map_or(0, |head| head.generation);
        Ok((fresh, currentness))
    }
}
