use crate::addressable_actor::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

pub(super) struct CompletionInput<'a> {
    pub delivery_item_ref: &'a str,
    pub delivery_token_ref: &'a str,
    pub semantic_event_ref: &'a str,
    pub semantic_commit_ref: &'a str,
}

pub(super) fn complete_dispatch(
    state: &EntityLedger,
    request: &EntityCall,
    input: CompletionInput<'_>,
) -> Result<super::super::PlannedChange, EntityError> {
    if state.phase != EntityPhase::Running {
        return Err(super::common::illegal(state.phase, "complete-delivery"));
    }
    if input.semantic_commit_ref.is_empty() {
        return Err(EntityError::DeliveryCommitRequired);
    }
    if state.completed_event_refs.len() >= MAX_ACTOR_COMPLETED_EVENTS {
        return Err(EntityError::CompletedEventCapacityExceeded);
    }
    let mut next = state.clone();
    next.completed_event_refs.push(input.semantic_event_ref.to_string());
    next.completed_event_refs.sort();
    next.completed_event_refs.dedup();
    next.mailbox_revision = next
        .mailbox_revision
        .checked_add(ADDRESSABLE_ACTOR_REVISION_INCREMENT)
        .ok_or(EntityError::CounterOverflow)?;
    next.last_activity_tick = request.logical_tick;
    let effects = vec![super::common::draft(
        EntityEffectIntentKind::AcknowledgeDelivery,
        None,
        Some(input.delivery_token_ref.to_string()),
    )];
    let _ = input.delivery_item_ref;
    debug_assert_eq!(next.phase, EntityPhase::Running);
    debug_assert!(next.mailbox_revision > state.mailbox_revision);
    Ok(super::common::change(EntityTransitionKind::DeliveryComplete, next, effects))
}

pub(super) fn record_unknown_effect(
    state: &EntityLedger,
    effect_ref: &str,
) -> Result<super::super::PlannedChange, EntityError> {
    if state.phase == EntityPhase::Stopped {
        return Err(super::common::illegal(state.phase, "record-unknown-effect"));
    }
    let mut next = state.clone();
    next.phase = EntityPhase::Degraded;
    next.active_wake_ref = None;
    next.unknown_effect_ref = Some(effect_ref.to_string());
    Ok(super::common::change(EntityTransitionKind::UnknownEffect, next, Vec::new()))
}

pub(super) struct UnknownEffectResolution<'a> {
    pub(super) effect_ref: &'a str,
    pub(super) resolution_ref: &'a str,
    pub(super) checkpoint_ref: &'a str,
}

pub(super) fn resolve_unknown_effect(
    state: &EntityLedger,
    resolution: UnknownEffectResolution<'_>,
) -> Result<super::super::PlannedChange, EntityError> {
    if state.phase != EntityPhase::Degraded || state.unknown_effect_ref.as_deref() != Some(resolution.effect_ref) {
        return Err(EntityError::UnknownEffectMismatch);
    }
    let mut next = state.clone();
    next.phase = EntityPhase::Recovering;
    next.unknown_effect_ref = None;
    next.checkpoint_ref = Some(resolution.checkpoint_ref.to_string());
    let effects = vec![
        super::common::draft(EntityEffectIntentKind::NotifyOperator, None, Some(resolution.resolution_ref.to_string())),
        super::common::draft(
            EntityEffectIntentKind::RestoreCheckpoint,
            None,
            Some(resolution.checkpoint_ref.to_string()),
        ),
    ];
    Ok(super::common::change(EntityTransitionKind::UnknownEffectResolved, next, effects))
}
