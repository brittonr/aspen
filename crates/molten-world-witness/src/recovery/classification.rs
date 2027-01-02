pub(super) struct Facts {
    pub binding: super::binding::Transaction,
    pub current: Option<molten_core::world_head::TipState>,
    pub retained: molten_core::world_witness::RetainedWitnessState,
    pub currentness: molten_core::world_witness::CurrentnessInput,
    pub receipt: Option<crate::records::Receipt>,
}

pub(super) fn classify(
    request: super::Request<'_>,
    facts: Facts,
    authority: &mut impl crate::FreshAdmission,
) -> molten_node_host::error::Result<molten_core::world_witness::ReconciliationDecision> {
    let Facts {
        binding,
        current,
        retained,
        mut currentness,
        receipt: historical,
    } = facts;
    let admitted = match molten_core::world_witness::validate_currentness(&currentness) {
        Ok(admitted) => admitted,
        Err(issue) => return Ok(molten_core::world_witness::ReconciliationDecision::Denied(issue)),
    };
    let proof = admitted
        .highest
        .as_ref()
        .ok_or_else(|| crate::store::failure("recovery requires independent proof"))?;
    let receipt = super::binding::identity(&molten_preserves_shell::content_ref_from_bytes(
        &crate::records::canonical_highest(proof)?,
    ))?;
    let publication_observation = publication(&request, &binding, current.as_ref());
    if current.as_ref() == Some(&request.stage.staged.transition.after)
        && !matches!(&retained, molten_core::world_witness::RetainedWitnessState::Present(highest)
            if highest.subject == proof.subject
                && highest.checkpoint.provider_id == proof.checkpoint.provider_id
                && highest.checkpoint.revision <= proof.checkpoint.revision
                && (highest.checkpoint.revision != proof.checkpoint.revision
                    || highest.checkpoint.checkpoint_id == proof.checkpoint.checkpoint_id)
                && highest.quorum.is_subset(&proof.quorum))
    {
        return Ok(molten_core::world_witness::ReconciliationDecision::Denied(
            molten_core::world_witness::WitnessIssue::MissingHighestState,
        ));
    }
    let authority_observation = observed_authority(&request, current.as_ref(), historical.as_ref(), authority)?;
    if current.as_ref() == Some(&request.stage.staged.transition.after)
        && matches!(&currentness.observation, Some(molten_core::world_witness::WitnessObservation::Available(observation))
            if observation.current_head.phase == molten_core::world_witness::CurrentHeadPhase::Reserved)
    {
        return Ok(molten_core::world_witness::ReconciliationDecision::Retryable);
    }
    // Completed operations use actual historical receipt roles, not a new
    // grant checked against an invented predecessor state.
    currentness.local_generation = request.stage.staged.transition.before.as_ref().map_or(0, |head| head.generation);
    debug_assert_eq!(proof.subject.claim_ref, request.stage.staged.transition.claim_ref);
    debug_assert_eq!(binding.stage_ref, request.stage.operation_ref);
    Ok(molten_core::world_witness::reconcile(&molten_core::world_witness::ReconciliationInput {
        finalization: molten_core::world_witness::FinalizationInput {
            staged: request.stage.staged.clone(),
            durable_stage: Some(request.stage.staged.clone()),
            current_head: current,
            authority: authority_observation,
            currentness,
        },
        publication_intent: binding.publication,
        publication_observation,
        reservation: binding.reservation,
        operation: binding.operation,
        terminal: Some(transactional_reconciliation_core::TerminalObservation::new(
            binding.reservation.plan_identity(),
            binding.reservation.operation_identity(),
            binding.reservation.attempt_identity(),
            transactional_reconciliation_core::EffectTerminal::Succeeded(receipt),
        )),
    }))
}
fn publication(
    request: &super::Request<'_>,
    binding: &super::binding::Transaction,
    current: Option<&molten_core::world_head::TipState>,
) -> transactional_reconciliation_core::PublicationObservation {
    let transition = &request.stage.staged.transition;
    debug_assert_eq!(binding.stage_ref, request.stage.operation_ref);
    debug_assert!(!transition.after.branch_id.as_str().is_empty());
    if current == Some(&transition.after) {
        transactional_reconciliation_core::PublicationObservation::Applied {
            predecessor: binding.publication.expected_revision(),
            successor: binding.publication.successor_revision(),
            successor_content_identity: binding.publication.successor_content_identity(),
        }
    } else if current == transition.before.as_ref() {
        transactional_reconciliation_core::PublicationObservation::NotApplied {
            current_revision: binding.publication.expected_revision(),
        }
    } else {
        transactional_reconciliation_core::PublicationObservation::NotApplied {
            current_revision: transactional_reconciliation_core::Revision::observed(
                current.map_or(0, |head| head.generation),
            ),
        }
    }
}

fn observed_authority(
    request: &super::Request<'_>,
    current: Option<&molten_core::world_head::TipState>,
    historical: Option<&crate::records::Receipt>,
    authority: &mut impl crate::FreshAdmission,
) -> molten_node_host::error::Result<molten_core::world_head::TipAuthorityObservation> {
    if current == Some(&request.stage.staged.transition.after) {
        let receipt = historical.ok_or_else(|| crate::store::failure("completed operation lacks durable receipt"))?;
        crate::records::receipt::validate(receipt)?;
        let is_operation_match = receipt.operation_id == request.stage.operation_ref
            && receipt.claim_ref == request.claim.claim_ref
            && receipt.local_persistence == crate::records::PersistenceDecision::Committed;
        let is_decisions_match = receipt.authentication_ref.as_str() == request.stage.authentication_ref
            && receipt.authority_ref.as_str() == request.stage.authority_ref;
        if !is_operation_match || !is_decisions_match {
            return Err(crate::store::failure("historical completion receipt substitutes operation or decision roles"));
        }
        return Ok(molten_core::world_head::TipAuthorityObservation {
            authority_ref: receipt.authority_ref.clone(),
            policy_ref: request.stage.staged.transition.after.policy_ref.clone(),
            admitted: receipt.branch_authorization == crate::records::RoleDecision::Admitted,
            observed_generation: request.stage.staged.transition.before.as_ref().map_or(0, |head| head.generation),
        });
    }
    let fresh = authority.recheck(request.claim, current)?;
    if !fresh.authentication_passed {
        return Err(crate::store::failure("recovery claim authentication denied"));
    }
    debug_assert!(fresh.authentication_passed);
    debug_assert_ne!(current, Some(&request.stage.staged.transition.after));
    Ok(fresh.authority)
}
