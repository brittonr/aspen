#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
mod common;
mod delivery;
mod lifecycle;
mod recovery;
mod wake;

use crate::addressable_actor::*;

pub(super) fn plan_operation(
    profile: &EntitySpec,
    state: &EntityLedger,
    request: &EntityCall,
) -> Result<super::PlannedChange, EntityError> {
    match &request.operation {
        EntityOperation::Wake { reason } => wake::notify(state, request, reason),
        EntityOperation::StartSucceeded { wake_ref } => wake::start_succeeded(state, request, wake_ref),
        EntityOperation::IdleSleep {
            checkpoint_ref,
            pending_mailbox_items,
            unresolved_effects,
        } => wake::idle_sleep(profile, state, request, wake::SleepInput {
            checkpoint_ref,
            pending_mailbox_items: *pending_mailbox_items,
            unresolved_effects: *unresolved_effects,
        }),
        EntityOperation::BeginDrain => lifecycle::begin_drain(state),
        EntityOperation::DrainSucceeded {
            checkpoint_ref,
            remaining_items,
        } => lifecycle::drain_succeeded(profile, state, checkpoint_ref, *remaining_items),
        EntityOperation::Stop => lifecycle::stop(state),
        EntityOperation::Degrade { failure_ref } => lifecycle::degrade(state, failure_ref),
        EntityOperation::BeginRecovery { checkpoint_ref } => recovery::begin_restore(state, checkpoint_ref),
        EntityOperation::RecoverySucceeded {
            checkpoint_ref,
            restored_classes,
            durable_state_ref,
        } => recovery::restore_succeeded(profile, state, request, recovery::RestoreSuccessInput {
            checkpoint_ref,
            restored_classes,
            durable_state_ref,
        }),
        EntityOperation::RecoveryFailed { failure_ref } => recovery::restore_failed(state, failure_ref),
        EntityOperation::CompleteDelivery {
            delivery_item_ref,
            delivery_token_ref,
            semantic_event_ref,
            semantic_commit_ref,
        } => delivery::complete_dispatch(state, request, delivery::CompletionInput {
            delivery_item_ref,
            delivery_token_ref,
            semantic_event_ref,
            semantic_commit_ref,
        }),
        EntityOperation::RecordUnknownEffect { effect_ref } => delivery::record_unknown_effect(state, effect_ref),
        EntityOperation::ResolveUnknownEffect {
            effect_ref,
            resolution_ref,
            checkpoint_ref,
        } => delivery::resolve_unknown_effect(state, delivery::UnknownEffectResolution {
            effect_ref,
            resolution_ref,
            checkpoint_ref,
        }),
    }
}
