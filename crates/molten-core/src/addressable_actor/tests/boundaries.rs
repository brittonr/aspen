use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

#[test]
fn delivery_ack_requires_a_durable_semantic_commit() {
    let profile = profile();
    let mut running = state(&profile);
    running.phase = EntityPhase::Running;
    let semantic_event_ref = reference("semantic-event");
    let complete = EntityOperation::CompleteDelivery {
        delivery_item_ref: reference("delivery-item"),
        delivery_token_ref: reference("delivery-token"),
        semantic_event_ref: semantic_event_ref.clone(),
        semantic_commit_ref: reference("semantic-commit"),
    };
    let transition = plan_entity_step(&profile, &running, &request(&running, "complete", WAKE_TICK, complete.clone()));
    assert_eq!(transition.decision, EntityDecision::Applied);
    assert_eq!(transition.effects[0].kind, EntityEffectIntentKind::AcknowledgeDelivery);
    assert_eq!(transition.next_state.completed_event_refs, vec![semantic_event_ref]);

    let duplicate = plan_entity_step(
        &profile,
        &transition.next_state,
        &request(&transition.next_state, "complete-again", WAKE_TICK, complete),
    );
    assert_eq!(duplicate.decision, EntityDecision::DuplicateReplay);
    assert!(duplicate.effects.is_empty());
}

#[test]
fn unknown_effect_blocks_automatic_work_until_explicit_resolution() {
    let profile = profile();
    let mut running = state(&profile);
    running.phase = EntityPhase::Running;
    let effect_ref = reference("uncertain-effect");
    let unknown = plan_entity_step(
        &profile,
        &running,
        &request(&running, "unknown", WAKE_TICK, EntityOperation::RecordUnknownEffect {
            effect_ref: effect_ref.clone(),
        }),
    );
    assert_eq!(unknown.next_state.phase, EntityPhase::Degraded);
    assert_eq!(unknown.next_state.unknown_effect_ref.as_deref(), Some(effect_ref.as_str()));
    assert!(!unknown.external_effect_retry_authorized);

    let blocked = plan_entity_step(
        &profile,
        &unknown.next_state,
        &request(&unknown.next_state, "blind-wake", SLEEP_TICK, EntityOperation::Wake { reason: message_wake() }),
    );
    assert_eq!(blocked.decision, EntityDecision::Unknown);
    assert_eq!(blocked.issue, Some(EntityError::UnknownExternalOutcome));
    assert!(blocked.effects.is_empty());

    let resolved = plan_entity_step(
        &profile,
        &unknown.next_state,
        &request(&unknown.next_state, "operator-resolution", SLEEP_TICK, EntityOperation::ResolveUnknownEffect {
            effect_ref,
            resolution_ref: reference("operator-resolution"),
            checkpoint_ref: reference("checkpoint"),
        }),
    );
    assert_eq!(resolved.next_state.phase, EntityPhase::Recovering);
    assert!(resolved.next_state.unknown_effect_ref.is_none());
    assert!(!resolved.external_effect_retry_authorized);
}

#[test]
fn generic_system_extension_binding_is_explicit() {
    let profile = profile();
    let mut actor = state(&profile);
    actor.phase = EntityPhase::Dormant;
    actor.checkpoint_ref = Some(reference("checkpoint"));
    let extension = crate::system_extension::LifecycleState {
        generation: crate::system_extension::Generation::new(actor.extension_generation),
        incarnation: crate::system_extension::Incarnation::new(0),
        phase: crate::system_extension::LifecyclePhase::Drained,
        restart_attempts: 0,
        health: crate::system_extension::HealthState::Stopped,
        checkpoint_ref: actor.checkpoint_ref.clone(),
    };
    assert!(validate_system_extension_binding(&actor, &extension).is_empty());

    let mut stale = extension;
    stale.generation = stale.generation.checked_add(1).expect("generation increment");
    stale.phase = crate::system_extension::LifecyclePhase::Running;
    let issues = validate_system_extension_binding(&actor, &stale);
    assert!(issues.contains(&EntityError::SystemExtensionGenerationMismatch));
    assert!(issues.contains(&EntityError::SystemExtensionPhaseMismatch));
}

#[test]
fn status_is_bounded_read_only_and_payload_free() {
    let profile = profile();
    let mut state = state(&profile);
    state.completed_event_refs = vec![reference("event-a"), reference("event-b")];
    state.completed_event_refs.sort();
    let status = project_entity_phase(&state, EntityPhaseProjectionInput {
        maximum_events: STATUS_LIMIT,
        evidence_refs: &[reference("evidence")],
    })
    .expect("status projection");
    assert!(status.truncated);
    assert_eq!(status.completed_event_refs.len(), STATUS_LIMIT);
    assert!(!status.payloads_rendered);
    assert!(!status.authorizes_mutation);
}

#[test]
fn timer_wake_and_bounded_drain_use_typed_effects() {
    let profile = profile();
    let initial = state(&profile);
    let timer = plan_entity_step(
        &profile,
        &initial,
        &request(&initial, "wake-timer", WAKE_TICK, EntityOperation::Wake {
            reason: WakeReason::Timer {
                timer_ref: reference("timer"),
            },
        }),
    );
    assert_eq!(timer.effects.len(), 2);
    assert_eq!(timer.effects[0].kind, EntityEffectIntentKind::StartRuntime);
    assert_eq!(timer.effects[1].kind, EntityEffectIntentKind::InvokeTimer);

    let mut running = state(&profile);
    running.phase = EntityPhase::Running;
    let draining =
        plan_entity_step(&profile, &running, &request(&running, "begin-drain", WAKE_TICK, EntityOperation::BeginDrain));
    let denied = plan_entity_step(
        &profile,
        &draining.next_state,
        &request(&draining.next_state, "drain-incomplete", SLEEP_TICK, EntityOperation::DrainSucceeded {
            checkpoint_ref: reference("drain-checkpoint"),
            remaining_items: 1,
        }),
    );
    assert_eq!(denied.issue, Some(EntityError::DrainNotComplete));
    let completed = plan_entity_step(
        &profile,
        &draining.next_state,
        &request(&draining.next_state, "drain-complete", SLEEP_TICK, EntityOperation::DrainSucceeded {
            checkpoint_ref: reference("drain-checkpoint"),
            remaining_items: 0,
        }),
    );
    assert_eq!(completed.next_state.phase, EntityPhase::Stopped);
    assert_eq!(completed.effects[0].kind, EntityEffectIntentKind::PersistCheckpoint);
    assert_eq!(completed.effects[1].kind, EntityEffectIntentKind::StopRuntime);
}

#[test]
fn missing_authority_resource_denial_and_failed_recovery_preserve_limits() {
    let profile = profile();
    let initial = state(&profile);
    let mut missing_authority =
        request(&initial, "missing-authority", WAKE_TICK, EntityOperation::Wake { reason: message_wake() });
    missing_authority.admission.authority_ref.clear();
    let denied_authority = plan_entity_step(&profile, &initial, &missing_authority);
    assert_eq!(denied_authority.decision, EntityDecision::Denied);
    assert!(denied_authority.effects.is_empty());

    let mut denied_resource =
        request(&initial, "resource-denied", WAKE_TICK, EntityOperation::Wake { reason: message_wake() });
    denied_resource.admission.resources_admitted = false;
    let denied_resource = plan_entity_step(&profile, &initial, &denied_resource);
    assert_eq!(denied_resource.issue, Some(EntityError::AdmissionDenied));
    assert_eq!(denied_resource.next_state, initial);

    let mut recovering = state(&profile);
    recovering.phase = EntityPhase::Recovering;
    recovering.checkpoint_ref = Some(reference("checkpoint"));
    let failed = plan_entity_step(
        &profile,
        &recovering,
        &request(&recovering, "recovery-failed", SLEEP_TICK, EntityOperation::RecoveryFailed {
            failure_ref: reference("restore-failure"),
        }),
    );
    assert_eq!(failed.next_state.phase, EntityPhase::Degraded);
    assert_eq!(failed.effects[0].kind, EntityEffectIntentKind::NotifyOperator);
}
