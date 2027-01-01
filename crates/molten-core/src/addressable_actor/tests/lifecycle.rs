use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

#[test]
fn profile_and_entity_key_admission_is_closed() {
    let profile = profile();
    assert!(validate_entity_profile(&profile).is_empty());
    let key = EntityKey {
        schema: ACTOR_KEY_SCHEMA.to_string(),
        namespace_ref: reference("namespace"),
        actor_type: "workspace-agent".to_string(),
        key: "tenant:alpha/workspace:one".to_string(),
    };
    assert!(validate_entity_key(&key).is_empty());
    assert!(crate::fabric::valid_blake3_ref(&identify_entity_key(&key)));

    let mut invalid = profile.clone();
    invalid.reference_source.revision = "main".to_string();
    invalid.non_claims.pop();
    let issues = validate_entity_profile(&invalid);
    assert!(issues.contains(&EntityError::ReferenceSourceMismatch));
    assert!(issues.contains(&EntityError::MissingNonClaim));

    let mut invalid_key = key;
    invalid_key.key = "bad key".to_string();
    assert!(validate_entity_key(&invalid_key).contains(&EntityError::MalformedActorKey));
}

#[test]
fn dormant_message_wake_binds_restore_start_and_delivery() {
    let profile = profile();
    let mut state = state(&profile);
    state.checkpoint_ref = Some(reference("checkpoint"));
    let request = request(&state, "wake-message", WAKE_TICK, EntityOperation::Wake { reason: message_wake() });
    let transition = plan_entity_step(&profile, &state, &request);
    assert_eq!(transition.decision, EntityDecision::Applied);
    assert_eq!(transition.kind, EntityTransitionKind::WakeStart);
    assert_eq!(transition.next_state.phase, EntityPhase::Starting);
    assert_eq!(transition.effects.len(), 3);
    assert_eq!(transition.effects[0].kind, EntityEffectIntentKind::RestoreCheckpoint);
    assert_eq!(transition.effects[1].kind, EntityEffectIntentKind::StartRuntime);
    assert_eq!(transition.effects[2].kind, EntityEffectIntentKind::DeliverMessage);
    assert!(transition.effects.iter().all(|effect| {
        effect.actor_key_ref == state.actor_key_ref
            && effect.placement_ref == state.placement_ref
            && effect.extension_generation == state.extension_generation
            && effect.requires_fresh_admission
    }));

    let mut stale = request;
    stale.actor_key_ref = reference("other-actor");
    let denied = plan_entity_step(&profile, &state, &stale);
    assert_eq!(denied.decision, EntityDecision::Denied);
    assert_eq!(denied.issue, Some(EntityError::StaleActorKey));
    assert!(denied.effects.is_empty());
    assert_eq!(denied.next_state, state);
}

#[test]
fn start_and_duplicate_wake_paths_are_fenced() {
    let profile = profile();
    let initial = state(&profile);
    let notify = request(&initial, "wake-one", WAKE_TICK, EntityOperation::Wake { reason: message_wake() });
    let waking = plan_entity_step(&profile, &initial, &notify).next_state;
    let duplicate = plan_entity_step(
        &profile,
        &waking,
        &request(&waking, "wake-two", WAKE_TICK, EntityOperation::Wake { reason: message_wake() }),
    );
    assert_eq!(duplicate.decision, EntityDecision::Denied);
    assert_eq!(duplicate.issue, Some(EntityError::ActiveWake));
    assert!(duplicate.effects.is_empty());

    let wake_ref = waking.active_wake_ref.clone().expect("active wake");
    let started = plan_entity_step(
        &profile,
        &waking,
        &request(&waking, "start-one", WAKE_TICK, EntityOperation::StartSucceeded { wake_ref }),
    );
    assert_eq!(started.next_state.phase, EntityPhase::Running);
    assert!(started.next_state.active_wake_ref.is_none());

    let replay = plan_entity_step(&profile, &initial, &notify);
    let duplicate_operation = plan_entity_step(&profile, &replay.next_state, &notify);
    assert_eq!(duplicate_operation.decision, EntityDecision::Denied);
    assert_eq!(duplicate_operation.issue, Some(EntityError::StaleLifecycleSequence));
}

#[test]
fn idle_sleep_requires_time_and_empty_runtime_work() {
    let profile = profile();
    let mut running = state(&profile);
    running.phase = EntityPhase::Running;
    running.last_activity_tick = WAKE_TICK;
    let checkpoint_ref = reference("sleep-checkpoint");

    let too_early = plan_entity_step(
        &profile,
        &running,
        &request(&running, "sleep-early", WAKE_TICK, EntityOperation::IdleSleep {
            checkpoint_ref: checkpoint_ref.clone(),
            pending_mailbox_items: 0,
            unresolved_effects: 0,
        }),
    );
    assert_eq!(too_early.issue, Some(EntityError::IdleThresholdNotReached));

    let pending = plan_entity_step(
        &profile,
        &running,
        &request(&running, "sleep-pending", SLEEP_TICK, EntityOperation::IdleSleep {
            checkpoint_ref: checkpoint_ref.clone(),
            pending_mailbox_items: 1,
            unresolved_effects: 0,
        }),
    );
    assert_eq!(pending.issue, Some(EntityError::PendingMailboxItems));

    let slept = plan_entity_step(
        &profile,
        &running,
        &request(&running, "sleep", SLEEP_TICK, EntityOperation::IdleSleep {
            checkpoint_ref: checkpoint_ref.clone(),
            pending_mailbox_items: 0,
            unresolved_effects: 0,
        }),
    );
    assert_eq!(slept.next_state.phase, EntityPhase::Dormant);
    assert_eq!(slept.next_state.checkpoint_ref.as_deref(), Some(checkpoint_ref.as_str()));
    assert_eq!(slept.effects[0].kind, EntityEffectIntentKind::PersistCheckpoint);
    assert_eq!(slept.effects[1].kind, EntityEffectIntentKind::StopRuntime);
}

#[test]
fn recovery_exposes_only_durable_survival_classes() {
    let profile = profile();
    let mut recovering = state(&profile);
    let checkpoint_ref = reference("recovery-checkpoint");
    recovering.phase = EntityPhase::Recovering;
    recovering.checkpoint_ref = Some(checkpoint_ref.clone());

    let denied = plan_entity_step(
        &profile,
        &recovering,
        &request(&recovering, "recover-process", SLEEP_TICK, EntityOperation::RecoverySucceeded {
            checkpoint_ref: checkpoint_ref.clone(),
            restored_classes: vec![SurvivalClass::DurableState, SurvivalClass::Processes],
            durable_state_ref: reference("durable-state"),
        }),
    );
    assert_eq!(
        denied.issue,
        Some(EntityError::RestoreClassDenied {
            class: SurvivalClass::Processes,
        })
    );

    let durable = vec![
        SurvivalClass::DurableState,
        SurvivalClass::MailboxEntries,
        SurvivalClass::CompletedSemanticEvents,
        SurvivalClass::Checkpoints,
    ];
    let restored = plan_entity_step(
        &profile,
        &recovering,
        &request(&recovering, "recover-durable", SLEEP_TICK, EntityOperation::RecoverySucceeded {
            checkpoint_ref,
            restored_classes: durable.clone(),
            durable_state_ref: reference("durable-state"),
        }),
    );
    assert_eq!(restored.decision, EntityDecision::Applied);
    assert_eq!(restored.next_state.phase, EntityPhase::Running);
    assert_eq!(restored.restored_classes, durable);
    assert_eq!(restored.effects[0].kind, EntityEffectIntentKind::StartRuntime);
}
