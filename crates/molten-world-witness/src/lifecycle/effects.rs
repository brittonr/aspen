pub(crate) struct Prepared<'a> {
    pub stage: &'a super::durable::Stage,
    pub claim: &'a molten_world_head::CanonicalWorldHeadClaim,
    pub currentness: &'a molten_core::world_witness::CurrentnessInput,
    pub reservation: &'a crate::provider::Reservation,
}

pub(crate) fn finalize<T: crate::provider::Transport, P: crate::provider::Ports>(
    store: &mut crate::store::Database<'_>,
    provider: &mut crate::provider::Index<T, P>,
    authority: &mut impl crate::FreshAdmission,
    input: Prepared<'_>,
) -> molten_node_host::error::Result<crate::Outcome> {
    let mut recheck = Recheck {
        provider,
        authority,
        input: Prepared { ..input },
    };
    let outcome = store.finalize(
        crate::store::FinalizeInput {
            stage: input.stage,
            claim: input.claim,
        },
        &mut recheck,
    )?;
    match outcome {
        molten_world_head::WorldHeadMutationOutcome::Stale => {
            if provider.orphan(input.reservation).is_err() {
                return Ok(super::shell::uncertain(input.stage, crate::WitnessUncertainty::Orphan));
            }
            Ok(crate::Outcome::Superseded)
        }
        molten_world_head::WorldHeadMutationOutcome::Uncertain => {
            Ok(super::shell::uncertain(input.stage, crate::WitnessUncertainty::LocalCommit))
        }
        molten_world_head::WorldHeadMutationOutcome::Applied
        | molten_world_head::WorldHeadMutationOutcome::AlreadyApplied => {
            complete(store, provider, input.reservation, input.currentness, input.stage)
        }
    }
}

fn observe<T: crate::provider::Transport, P: crate::provider::Ports>(
    provider: &mut crate::provider::Index<T, P>,
    reservation: &crate::provider::Reservation,
    template: &molten_core::world_witness::CurrentnessInput,
    stage: &super::durable::Stage,
) -> molten_node_host::error::Result<molten_core::world_witness::CurrentnessInput> {
    let observation = provider.observe_reserved(reservation).map_err(crate::store::failure)?;
    normalized(provider, reservation, template, stage, &observation)
}

fn normalized<T: crate::provider::Transport, P: crate::provider::Ports>(
    provider: &mut crate::provider::Index<T, P>,
    reservation: &crate::provider::Reservation,
    template: &molten_core::world_witness::CurrentnessInput,
    stage: &super::durable::Stage,
    observation: &crate::provider::Observation,
) -> molten_node_host::error::Result<molten_core::world_witness::CurrentnessInput> {
    let mut currentness = template.clone();
    currentness.operation_id = stage.operation_ref.clone();
    currentness.subject = molten_core::world_witness::subject(&stage.staged);
    currentness.local_generation = stage.staged.transition.before.as_ref().map_or(0, |state| state.generation);
    currentness.now = provider.observed_at()?;
    currentness.observation = Some(
        provider
            .normalize(observation, crate::provider::normalize::Input {
                contract: &template.policy.provider,
                subject: &currentness.subject,
                retained: &template.retained,
                observed_at: currentness.now,
                operation_id: &stage.operation_ref,
                reservation,
            })
            .map_err(crate::store::failure)?,
    );
    Ok(currentness)
}

struct Recheck<'a, T, P, A> {
    provider: &'a mut crate::provider::Index<T, P>,
    authority: &'a mut A,
    input: Prepared<'a>,
}

impl<T, P, A> crate::WitnessRecheck for Recheck<'_, T, P, A>
where
    T: crate::provider::Transport,
    P: crate::provider::Ports,
    A: crate::FreshAdmission,
{
    fn recheck(
        &mut self,
        claim: &molten_world_head::CanonicalWorldHeadClaim,
        observed: Option<&molten_core::world_head::WorldHeadState>,
        retained: molten_core::world_witness::RetainedWitnessState,
    ) -> molten_node_host::error::Result<(
        molten_world_head::WorldHeadFreshAdmission,
        molten_core::world_witness::CurrentnessInput,
    )> {
        let mut template = self.input.currentness.clone();
        template.retained = retained;
        let currentness = observe(self.provider, self.input.reservation, &template, self.input.stage)?;
        if self.authority.witness_policy_ref()? != super::durable::policy_identity(&self.input.stage.witness_policy)? {
            return Err(crate::store::failure("installed witness policy changed before final CAS"));
        }
        let fresh = self.authority.recheck(claim, observed)?;
        Ok((fresh, currentness))
    }
}

pub(crate) fn complete<T: crate::provider::Transport, P: crate::provider::Ports>(
    store: &mut crate::store::Database<'_>,
    provider: &mut crate::provider::Index<T, P>,
    reservation: &crate::provider::Reservation,
    template: &molten_core::world_witness::CurrentnessInput,
    stage: &super::durable::Stage,
) -> molten_node_host::error::Result<crate::Outcome> {
    let observation = match provider.commit(reservation) {
        Ok(observation) => observation,
        Err(_) => return Ok(super::shell::uncertain(stage, crate::WitnessUncertainty::ExternalCommit)),
    };
    let mut original = template.clone();
    original.retained = stage.staged.retained.clone();
    original.policy = stage.witness_policy.clone();
    let currentness = normalized(provider, reservation, &original, stage, &observation)?;
    let admitted = molten_core::world_witness::validate_committed_currentness(&currentness)
        .map_err(|issue| crate::store::failure(format!("committed currentness denied: {issue:?}")))?;
    let receipt = stage.receipt(admitted.highest, crate::records::RoleDecision::Admitted)?;
    if store.complete(stage, &receipt).is_err() {
        return Ok(super::shell::uncertain(stage, crate::WitnessUncertainty::LocalCommit));
    }
    Ok(crate::Outcome::Committed {
        receipt_ref: crate::records::receipt::identity(&receipt)?,
    })
}
