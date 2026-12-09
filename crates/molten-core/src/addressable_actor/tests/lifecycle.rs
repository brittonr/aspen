use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

#[test]
fn profile_and_actor_key_admission_is_closed() {
    let profile = profile();
    assert!(validate_addressable_actor_profile(&profile).is_empty());
    let key = ActorKey {
        schema: ACTOR_KEY_SCHEMA.to_string(),
        namespace_ref: reference("namespace"),
        actor_type: "workspace-agent".to_string(),
        key: "tenant:alpha/workspace:one".to_string(),
    };
    assert!(validate_actor_key(&key).is_empty());
    assert!(crate::fabric::valid_blake3_ref(&identify_actor_key(&key)));

    let mut invalid = profile.clone();
    invalid.reference_source.revision = "main".to_string();
    invalid.non_claims.pop();
    let issues = validate_addressable_actor_profile(&invalid);
    assert!(issues.contains(&ActorIssue::ReferenceSourceMismatch));
    assert!(issues.contains(&ActorIssue::MissingNonClaim));

    let mut invalid_key = key;
    invalid_key.key = "bad key".to_string();
    assert!(validate_actor_key(&invalid_key).contains(&ActorIssue::MalformedActorKey));
}

#[test]
fn dormant_message_wake_binds_restore_start_and_delivery() {
    let profile = profile();
    let mut state = state(&profile);
    state.checkpoint_ref = Some(reference("checkpoint"));
    let request = request(&state, "wake-message", WAKE_TICK, ActorOperation::Wake { reason: message_wake() });
    let transition = plan_actor_transition(&profile, &state, &request);
    assert_eq!(transition.decision, ActorDecision::Applied);
    assert_eq!(transition.kind, ActorTransitionKind::WakeStart);
    assert_eq!(transition.next_state.phase, ActorPhase::Starting);
    assert_eq!(transition.effects.len(), 3);
    assert_eq!(transition.effects[0].kind, ActorEffectIntentKind::RestoreCheckpoint);
    assert_eq!(transition.effects[1].kind, ActorEffectIntentKind::StartRuntime);
    assert_eq!(transition.effects[2].kind, ActorEffectIntentKind::DeliverMessage);
    assert!(transition.effects.iter().all(|effect| {
        effect.actor_key_ref == state.actor_key_ref
            && effect.placement_ref == state.placement_ref
            && effect.extension_generation == state.extension_generation
            && effect.requires_fresh_admission
    }));

    let mut stale = request;
    stale.actor_key_ref = reference("other-actor");
    let denied = plan_actor_transition(&profile, &state, &stale);
    assert_eq!(denied.decision, ActorDecision::Denied);
    assert_eq!(denied.issue, Some(ActorIssue::StaleActorKey));
    assert!(denied.effects.is_empty());
    assert_eq!(denied.next_state, state);
}

#[test]
fn start_and_duplicate_wake_paths_are_fenced() {
    let profile = profile();
    let initial = state(&profile);
    let wake = request(&initial, "wake-one", WAKE_TICK, ActorOperation::Wake { reason: message_wake() });
    let waking = plan_actor_transition(&profile, &initial, &wake).next_state;
    let duplicate = plan_actor_transition(
        &profile,
        &waking,
        &request(&waking, "wake-two", WAKE_TICK, ActorOperation::Wake { reason: message_wake() }),
    );
    assert_eq!(duplicate.decision, ActorDecision::Denied);
    assert_eq!(duplicate.issue, Some(ActorIssue::ActiveWake));
    assert!(duplicate.effects.is_empty());

    let wake_ref = waking.active_wake_ref.clone().expect("active wake");
    let started = plan_actor_transition(
        &profile,
        &waking,
        &request(&waking, "start-one", WAKE_TICK, ActorOperation::StartSucceeded { wake_ref }),
    );
    assert_eq!(started.next_state.phase, ActorPhase::Running);
    assert!(started.next_state.active_wake_ref.is_none());

    let replay = plan_actor_transition(&profile, &initial, &wake);
    let duplicate_operation = plan_actor_transition(&profile, &replay.next_state, &wake);
    assert_eq!(duplicate_operation.decision, ActorDecision::Denied);
    assert_eq!(duplicate_operation.issue, Some(ActorIssue::StaleLifecycleSequence));
}

#[test]
fn idle_sleep_requires_time_and_empty_runtime_work() {
    let profile = profile();
    let mut running = state(&profile);
    running.phase = ActorPhase::Running;
    running.last_activity_tick = WAKE_TICK;
    let checkpoint_ref = reference("sleep-checkpoint");

    let too_early = plan_actor_transition(
        &profile,
        &running,
        &request(&running, "sleep-early", WAKE_TICK, ActorOperation::IdleSleep {
            checkpoint_ref: checkpoint_ref.clone(),
            pending_mailbox_items: 0,
            unresolved_effects: 0,
        }),
    );
    assert_eq!(too_early.issue, Some(ActorIssue::IdleThresholdNotReached));

    let pending = plan_actor_transition(
        &profile,
        &running,
        &request(&running, "sleep-pending", SLEEP_TICK, ActorOperation::IdleSleep {
            checkpoint_ref: checkpoint_ref.clone(),
            pending_mailbox_items: 1,
            unresolved_effects: 0,
        }),
    );
    assert_eq!(pending.issue, Some(ActorIssue::PendingMailboxItems));

    let slept = plan_actor_transition(
        &profile,
        &running,
        &request(&running, "sleep", SLEEP_TICK, ActorOperation::IdleSleep {
            checkpoint_ref: checkpoint_ref.clone(),
            pending_mailbox_items: 0,
            unresolved_effects: 0,
        }),
    );
    assert_eq!(slept.next_state.phase, ActorPhase::Dormant);
    assert_eq!(slept.next_state.checkpoint_ref.as_deref(), Some(checkpoint_ref.as_str()));
    assert_eq!(slept.effects[0].kind, ActorEffectIntentKind::PersistCheckpoint);
    assert_eq!(slept.effects[1].kind, ActorEffectIntentKind::StopRuntime);
}

#[test]
fn recovery_exposes_only_durable_survival_classes() {
    let profile = profile();
    let mut recovering = state(&profile);
    let checkpoint_ref = reference("recovery-checkpoint");
    recovering.phase = ActorPhase::Recovering;
    recovering.checkpoint_ref = Some(checkpoint_ref.clone());

    let denied = plan_actor_transition(
        &profile,
        &recovering,
        &request(&recovering, "recover-process", SLEEP_TICK, ActorOperation::RecoverySucceeded {
            checkpoint_ref: checkpoint_ref.clone(),
            restored_classes: vec![SurvivalClass::DurableState, SurvivalClass::Processes],
            durable_state_ref: reference("durable-state"),
        }),
    );
    assert_eq!(
        denied.issue,
        Some(ActorIssue::RestoreClassDenied {
            class: SurvivalClass::Processes,
        })
    );

    let durable = vec![
        SurvivalClass::DurableState,
        SurvivalClass::MailboxEntries,
        SurvivalClass::CompletedSemanticEvents,
        SurvivalClass::Checkpoints,
    ];
    let restored = plan_actor_transition(
        &profile,
        &recovering,
        &request(&recovering, "recover-durable", SLEEP_TICK, ActorOperation::RecoverySucceeded {
            checkpoint_ref,
            restored_classes: durable.clone(),
            durable_state_ref: reference("durable-state"),
        }),
    );
    assert_eq!(restored.decision, ActorDecision::Applied);
    assert_eq!(restored.next_state.phase, ActorPhase::Running);
    assert_eq!(restored.restored_classes, durable);
    assert_eq!(restored.effects[0].kind, ActorEffectIntentKind::StartRuntime);
}
