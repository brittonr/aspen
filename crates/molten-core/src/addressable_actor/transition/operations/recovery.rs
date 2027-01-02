use crate::addressable_actor::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

pub(super) struct RestoreSuccessInput<'a> {
    pub checkpoint_ref: &'a str,
    pub restored_classes: &'a [SurvivalClass],
    pub durable_state_ref: &'a str,
}

pub(super) fn begin_restore(
    state: &EntityLedger,
    checkpoint_ref: &str,
) -> Result<super::super::PlannedChange, EntityError> {
    if !matches!(state.phase, EntityPhase::Dormant | EntityPhase::Degraded) {
        return Err(super::common::illegal(state.phase, "begin-recovery"));
    }
    if state.checkpoint_ref.as_ref().is_some_and(|stored| stored != checkpoint_ref) {
        return Err(EntityError::MissingCheckpoint);
    }
    let mut next = state.clone();
    next.phase = EntityPhase::Recovering;
    next.checkpoint_ref = Some(checkpoint_ref.to_string());
    let effects = vec![super::common::draft(
        EntityEffectIntentKind::RestoreCheckpoint,
        None,
        Some(checkpoint_ref.to_string()),
    )];
    Ok(super::common::change(EntityTransitionKind::RecoveryBegin, next, effects))
}

pub(super) fn restore_succeeded(
    profile: &EntitySpec,
    state: &EntityLedger,
    request: &EntityCall,
    input: RestoreSuccessInput<'_>,
) -> Result<super::super::PlannedChange, EntityError> {
    if state.phase != EntityPhase::Recovering {
        return Err(super::common::illegal(state.phase, "recovery-succeeded"));
    }
    if state.checkpoint_ref.as_deref() != Some(input.checkpoint_ref) {
        return Err(EntityError::MissingCheckpoint);
    }
    if let Some(issue) = validate_restore_classes(&profile.survival, input.restored_classes).into_iter().next() {
        return Err(issue);
    }
    let mut next = state.clone();
    next.phase = EntityPhase::Running;
    next.durable_state_ref = Some(input.durable_state_ref.to_string());
    next.last_activity_tick = request.logical_tick;
    let effects = vec![super::common::draft(EntityEffectIntentKind::StartRuntime, None, None)];
    debug_assert_eq!(next.phase, EntityPhase::Running);
    debug_assert_eq!(next.durable_state_ref.as_deref(), Some(input.durable_state_ref));
    Ok(super::super::PlannedChange {
        kind: EntityTransitionKind::RecoveryComplete,
        next,
        effects,
        restored_classes: input.restored_classes.to_vec(),
    })
}

pub(super) fn restore_failed(
    state: &EntityLedger,
    failure_ref: &str,
) -> Result<super::super::PlannedChange, EntityError> {
    if state.phase != EntityPhase::Recovering {
        return Err(super::common::illegal(state.phase, "recovery-failed"));
    }
    let mut next = state.clone();
    next.phase = EntityPhase::Degraded;
    let effects = vec![super::common::draft(
        EntityEffectIntentKind::NotifyOperator,
        None,
        Some(failure_ref.to_string()),
    )];
    Ok(super::common::change(EntityTransitionKind::RecoveryFailed, next, effects))
}
