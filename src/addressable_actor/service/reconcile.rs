use super::*;

pub(super) fn reconcile_unknown_commit(
    commit_port: &impl ActorCommitPort,
    request: &CommitRequest,
    original: Option<CommitObservation>,
) -> Result<(ServiceStatus, CommitObservation)> {
    let observed = commit_port.load(&request.actor_key_ref).map_err(Error::Port)?;
    let (status, state_ref) = if observed.as_ref() == Some(&request.next) {
        (ServiceStatus::AppliedAfterReconciliation, Some(request.next.state_ref.clone()))
    } else if expected_matches(&request.expected, observed.as_ref()) {
        (ServiceStatus::NotAppliedAfterReconciliation, observed.map(|published| published.state_ref))
    } else {
        (ServiceStatus::Unknown, observed.map(|published| published.state_ref))
    };
    debug_assert!(matches!(
        status,
        ServiceStatus::AppliedAfterReconciliation
            | ServiceStatus::NotAppliedAfterReconciliation
            | ServiceStatus::Unknown
    ));
    debug_assert!(!request.actor_key_ref.is_empty());
    Ok((
        status,
        original.unwrap_or(CommitObservation {
            disposition: CommitDisposition::Unknown,
            currentness: CommitCurrentness::Unknown,
            durability: DurabilityOutcome::Unknown,
            engine_epoch: request.requested_engine_epoch,
            observed_state_ref: state_ref,
        }),
    ))
}

pub(super) fn record_unknown_effect_state(
    commit_port: &mut impl ActorCommitPort,
    service: &Request<'_>,
    current: &PublishedState,
    effect: &EntityEffectIntent,
) -> Result<PublishedState> {
    let internal_request = EntityCall {
        schema: ACTOR_REQUEST_SCHEMA.to_string(),
        operation_id: format!("{UNKNOWN_EFFECT_OPERATION_PREFIX}{}", effect.effect_ref),
        actor_key_ref: current.state.actor_key_ref.clone(),
        placement_ref: current.state.placement_ref.clone(),
        extension_generation: current.state.extension_generation,
        expected_lifecycle_sequence: current.state.lifecycle_sequence,
        logical_tick: service.request.logical_tick,
        admission: service.request.admission.clone(),
        operation: EntityOperation::RecordUnknownEffect {
            effect_ref: effect.effect_ref.clone(),
        },
    };
    let transition = plan_entity_step(service.profile, &current.state, &internal_request);
    if transition.decision != EntityDecision::Applied {
        return Ok(current.clone());
    }
    let next = PublishedState::from_state(transition.next_state);
    let request = CommitRequest {
        actor_key_ref: current.state.actor_key_ref.clone(),
        expected: ExpectedState {
            state_ref: Some(current.state_ref.clone()),
            revision: current.revision,
        },
        next: next.clone(),
        requested_engine_epoch: service.requested_engine_epoch,
    };
    let (status, _observation) = commit_with_reconciliation(commit_port, &request)?;
    debug_assert!(!next.state_ref.is_empty());
    debug_assert_eq!(transition.decision, EntityDecision::Applied);
    if status.commit_confirmed() {
        Ok(next)
    } else {
        Ok(current.clone())
    }
}

pub(super) fn status_from_observation(observation: &CommitObservation, request: &CommitRequest) -> ServiceStatus {
    if observation.engine_epoch != request.requested_engine_epoch
        || !observation.currentness.is_current()
        || observation.durability != DurabilityOutcome::Durable
    {
        return ServiceStatus::Unknown;
    }
    match observation.disposition {
        CommitDisposition::Applied => ServiceStatus::Applied,
        CommitDisposition::AlreadyApplied => ServiceStatus::AlreadyApplied,
        CommitDisposition::Stale => ServiceStatus::Stale,
        CommitDisposition::Unknown => ServiceStatus::Unknown,
    }
}

pub(super) fn publish_status(
    status_port: &mut impl ActorStatusPort,
    state: &PublishedState,
    effect_observations: &[EffectObservation],
) -> Result<StatusObservation> {
    let evidence_refs = effect_observations
        .iter()
        .filter_map(|observation| observation.outcome_ref.clone())
        .collect::<Vec<_>>();
    let status = project_entity_phase(&state.state, EntityPhaseProjectionInput {
        maximum_events: MAX_ACTOR_STATUS_EVENTS,
        evidence_refs: &evidence_refs,
    })
    .map_err(Error::Status)?;
    match status_port.publish_status(&status) {
        Ok(observation) => Ok(observation),
        Err(error) => Ok(StatusObservation {
            status_ref: None,
            outcome_unknown: error.outcome_unknown,
        }),
    }
}

pub(super) fn no_commit_outcome(
    transition: EntityTransition,
    status: ServiceStatus,
    service: &Request<'_>,
    status_port: &mut impl ActorStatusPort,
) -> Result<Outcome> {
    let final_state = PublishedState::from_state(transition.next_state.clone());
    let effect_observations = Vec::new();
    let status_observation = publish_status(status_port, &final_state, &effect_observations)?;
    let commit = CommitObservation {
        disposition: CommitDisposition::Stale,
        currentness: CommitCurrentness::Unknown,
        durability: DurabilityOutcome::Unknown,
        engine_epoch: service.requested_engine_epoch,
        observed_state_ref: Some(final_state.state_ref.clone()),
    };
    let receipt = build_receipt(ReceiptInput {
        transition: &transition,
        final_state: &final_state,
        status,
        commit: &commit,
        effects: &effect_observations,
        status_observation: &status_observation,
    })?;
    debug_assert!(!receipt.receipt_ref.is_empty());
    debug_assert!(effect_observations.is_empty());
    Ok(Outcome {
        transition,
        receipt,
        commit_observation: None,
        effect_observations,
        status_observation,
        final_state,
    })
}

pub(super) struct ReceiptInput<'a> {
    pub(super) transition: &'a EntityTransition,
    pub(super) final_state: &'a PublishedState,
    pub(super) status: ServiceStatus,
    pub(super) commit: &'a CommitObservation,
    pub(super) effects: &'a [EffectObservation],
    pub(super) status_observation: &'a StatusObservation,
}

pub(super) fn build_receipt(input: ReceiptInput<'_>) -> Result<CanonicalCommitReceipt> {
    let ReceiptInput {
        transition,
        final_state,
        status,
        commit,
        effects,
        status_observation,
    } = input;
    debug_assert!(!transition.request_ref.is_empty());
    debug_assert!(!final_state.state_ref.is_empty());
    canonical_commit_receipt(&CommitReceipt {
        actor_key_ref: transition.next_state.actor_key_ref.clone(),
        request_ref: transition.request_ref.clone(),
        operation_ref: transition.operation_ref.clone(),
        before_state_ref: transition.before_state_ref.clone(),
        planned_state_ref: transition.after_state_ref.clone(),
        final_state_ref: final_state.state_ref.clone(),
        revision: final_state.revision,
        status,
        currentness: commit.currentness,
        durability: commit.durability,
        engine_epoch: commit.engine_epoch,
        effect_observations: effects.to_vec(),
        status_ref: status_observation.status_ref.clone(),
        issue: transition.issue.clone(),
        authorizes_future_mutation: false,
        authorizes_effects: false,
        authorizes_retry: false,
        claims_exactly_once: false,
        claims_runtime_survival: false,
        non_claims: required_entity_non_claims(),
    })
    .map_err(|error| Error::Receipt(error.to_string()))
}

pub(super) fn stale_transition(state: &EntityLedger, request: &EntityCall) -> EntityTransition {
    let request_ref = identify_entity_request(request);
    let operation_ref = identify_entity_operation(&request_ref, &request.operation);
    let state_ref = identify_entity_state(state);
    debug_assert!(!request_ref.is_empty());
    debug_assert!(!state_ref.is_empty());
    EntityTransition {
        schema: ACTOR_TRANSITION_SCHEMA.to_string(),
        decision: EntityDecision::Denied,
        kind: EntityTransitionKind::DeniedPreserve,
        request_ref,
        operation_ref,
        before_state_ref: state_ref.clone(),
        after_state_ref: state_ref,
        next_state: state.clone(),
        effects: Vec::new(),
        restored_classes: Vec::new(),
        issue: Some(EntityError::StaleLifecycleSequence),
        effects_require_fresh_admission: true,
        external_effect_retry_authorized: false,
        receipt_authority: false,
    }
}

pub(super) fn synthetic_effect_observation(
    effect: &EntityEffectIntent,
    disposition: EffectDisposition,
    label: &str,
) -> EffectObservation {
    let mut hasher =
        blake3::Hasher::new_derive_key("onixresearch.molten.addressable-actor-synthetic-effect-observation.v1");
    hasher.update(effect.effect_ref.as_bytes());
    hasher.update(label.as_bytes());
    EffectObservation {
        effect_ref: effect.effect_ref.clone(),
        admission_ref: format!("blake3:{}", hasher.finalize().to_hex()),
        disposition,
        outcome_ref: None,
    }
}

pub(super) fn expected_matches(expected: &ExpectedState, observed: Option<&PublishedState>) -> bool {
    match (&expected.state_ref, observed) {
        (None, None) => expected.revision == ADDRESSABLE_ACTOR_INITIAL_REVISION,
        (Some(expected_ref), Some(observed)) => {
            expected.revision == observed.revision && expected_ref == &observed.state_ref
        }
        _ => false,
    }
}
