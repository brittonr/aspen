use crate::addressable_actor::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

pub(super) struct SleepInput<'a> {
    pub checkpoint_ref: &'a str,
    pub pending_mailbox_items: u32,
    pub unresolved_effects: u32,
}

pub(super) fn notify(
    state: &EntityLedger,
    request: &EntityCall,
    reason: &WakeReason,
) -> Result<super::super::PlannedChange, EntityError> {
    let wake_ref = identify_entity_wake(reason);
    let mut next = state.clone();
    next.last_activity_tick = request.logical_tick;
    let mut effects = Vec::with_capacity(MAX_ACTOR_EFFECTS_PER_TRANSITION);
    let kind = match state.phase {
        EntityPhase::Dormant => {
            next.phase = EntityPhase::Starting;
            next.active_wake_ref = Some(wake_ref.clone());
            if let Some(checkpoint_ref) = &state.checkpoint_ref {
                effects.push(super::common::draft(
                    EntityEffectIntentKind::RestoreCheckpoint,
                    Some(wake_ref.clone()),
                    Some(checkpoint_ref.clone()),
                ));
            }
            effects.push(super::common::draft(EntityEffectIntentKind::StartRuntime, Some(wake_ref.clone()), None));
            effects.push(super::common::wake_effect(reason, &wake_ref));
            EntityTransitionKind::WakeStart
        }
        EntityPhase::Running => {
            next.active_wake_ref = None;
            effects.push(super::common::wake_effect(reason, &wake_ref));
            EntityTransitionKind::WakeDispatch
        }
        EntityPhase::Starting if state.active_wake_ref.as_deref() == Some(wake_ref.as_str()) => {
            return Err(EntityError::ActiveWake);
        }
        phase => return Err(super::common::illegal(phase, "wake")),
    };
    debug_assert!(!effects.is_empty());
    debug_assert_eq!(next.last_activity_tick, request.logical_tick);
    Ok(super::common::change(kind, next, effects))
}

pub(super) fn start_succeeded(
    state: &EntityLedger,
    request: &EntityCall,
    wake_ref: &str,
) -> Result<super::super::PlannedChange, EntityError> {
    if state.phase != EntityPhase::Starting {
        return Err(super::common::illegal(state.phase, "start-succeeded"));
    }
    if state.active_wake_ref.as_deref() != Some(wake_ref) {
        return Err(EntityError::WakeMismatch);
    }
    let mut next = state.clone();
    next.phase = EntityPhase::Running;
    next.active_wake_ref = None;
    next.last_activity_tick = request.logical_tick;
    Ok(super::common::change(EntityTransitionKind::StartComplete, next, Vec::new()))
}

pub(super) fn idle_sleep(
    profile: &EntitySpec,
    state: &EntityLedger,
    request: &EntityCall,
    input: SleepInput<'_>,
) -> Result<super::super::PlannedChange, EntityError> {
    if state.phase != EntityPhase::Running {
        return Err(super::common::illegal(state.phase, "idle-sleep"));
    }
    if input.pending_mailbox_items != 0 {
        return Err(EntityError::PendingMailboxItems);
    }
    if input.unresolved_effects != 0 {
        return Err(EntityError::UnresolvedEffects);
    }
    let idle_deadline =
        state.last_activity_tick.checked_add(profile.idle_after_ticks).ok_or(EntityError::CounterOverflow)?;
    if request.logical_tick < idle_deadline {
        return Err(EntityError::IdleThresholdNotReached);
    }
    let mut next = state.clone();
    next.phase = EntityPhase::Dormant;
    next.checkpoint_ref = Some(input.checkpoint_ref.to_string());
    next.active_wake_ref = None;
    let effects = vec![
        super::common::draft(EntityEffectIntentKind::PersistCheckpoint, None, Some(input.checkpoint_ref.to_string())),
        super::common::draft(EntityEffectIntentKind::StopRuntime, None, None),
    ];
    debug_assert_eq!(next.phase, EntityPhase::Dormant);
    debug_assert!(request.logical_tick >= idle_deadline);
    Ok(super::common::change(EntityTransitionKind::Sleep, next, effects))
}
