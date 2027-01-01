use crate::addressable_actor::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

pub(super) fn begin_drain(state: &EntityLedger) -> Result<super::super::PlannedChange, EntityError> {
    if state.phase != EntityPhase::Running {
        return Err(super::common::illegal(state.phase, "begin-drain"));
    }
    let mut next = state.clone();
    next.phase = EntityPhase::Draining;
    Ok(super::common::change(EntityTransitionKind::DrainBegin, next, Vec::new()))
}

pub(super) fn drain_succeeded(
    profile: &EntitySpec,
    state: &EntityLedger,
    checkpoint_ref: &str,
    remaining_items: u32,
) -> Result<super::super::PlannedChange, EntityError> {
    if state.phase != EntityPhase::Draining {
        return Err(super::common::illegal(state.phase, "drain-succeeded"));
    }
    if remaining_items != 0 || remaining_items > profile.maximum_drain_items {
        return Err(EntityError::DrainNotComplete);
    }
    let mut next = state.clone();
    next.phase = EntityPhase::Stopped;
    next.checkpoint_ref = Some(checkpoint_ref.to_string());
    let effects = vec![
        super::common::draft(EntityEffectIntentKind::PersistCheckpoint, None, Some(checkpoint_ref.to_string())),
        super::common::draft(EntityEffectIntentKind::StopRuntime, None, None),
    ];
    Ok(super::common::change(EntityTransitionKind::DrainComplete, next, effects))
}

pub(super) fn stop(state: &EntityLedger) -> Result<super::super::PlannedChange, EntityError> {
    if state.phase == EntityPhase::Stopped {
        return Err(super::common::illegal(state.phase, "stop"));
    }
    let mut next = state.clone();
    let is_runtime_live = matches!(state.phase, EntityPhase::Starting | EntityPhase::Running | EntityPhase::Draining);
    next.phase = EntityPhase::Stopped;
    next.active_wake_ref = None;
    let effects = if is_runtime_live {
        vec![super::common::draft(EntityEffectIntentKind::StopRuntime, None, None)]
    } else {
        Vec::new()
    };
    Ok(super::common::change(EntityTransitionKind::Stop, next, effects))
}

pub(super) fn degrade(state: &EntityLedger, failure_ref: &str) -> Result<super::super::PlannedChange, EntityError> {
    if state.phase == EntityPhase::Stopped {
        return Err(super::common::illegal(state.phase, "degrade"));
    }
    let mut next = state.clone();
    next.phase = EntityPhase::Degraded;
    next.active_wake_ref = None;
    let effects = vec![super::common::draft(
        EntityEffectIntentKind::NotifyOperator,
        None,
        Some(failure_ref.to_string()),
    )];
    Ok(super::common::change(EntityTransitionKind::Degrade, next, effects))
}
