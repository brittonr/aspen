#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
mod framing;

use super::*;

const KEY_IDENTITY_DOMAIN: &str = "onixresearch.molten.addressable-actor-key.v1";
const PROFILE_IDENTITY_DOMAIN: &str = "onixresearch.molten.addressable-actor-profile.v1";
const STATE_IDENTITY_DOMAIN: &str = "onixresearch.molten.addressable-actor-state.v1";
const REQUEST_IDENTITY_DOMAIN: &str = "onixresearch.molten.addressable-actor-request.v1";
const OPERATION_IDENTITY_DOMAIN: &str = "onixresearch.molten.addressable-actor-operation.v1";
const EFFECT_IDENTITY_DOMAIN: &str = "onixresearch.molten.addressable-actor-effect.v1";
const WAKE_IDENTITY_DOMAIN: &str = "onixresearch.molten.addressable-actor-wake.v1";

#[must_use]
pub fn identify_entity_key(key: &EntityKey) -> String {
    let mut framed = crate::shared::FramedHasher::new(KEY_IDENTITY_DOMAIN);
    framed.field("schema").text(&key.schema);
    framed.field("namespace-ref").text(&key.namespace_ref);
    framed.field("actor-type").text(&key.actor_type);
    framed.field("key").text(&key.key);
    framed.finish()
}

#[must_use]
pub fn identify_entity_profile(profile: &EntitySpec) -> String {
    let mut framed = crate::shared::FramedHasher::new(PROFILE_IDENTITY_DOMAIN);
    framed.field("schema").text(&profile.schema);
    framed.field("profile-id").text(&profile.profile_id);
    framed.number("profile-version", u64::from(profile.profile_version));
    framed.field("reference-repository").text(&profile.reference_source.repository);
    framed.field("reference-revision").text(&profile.reference_source.revision);
    framed.field("reference-license").text(&profile.reference_source.license);
    for concept in &profile.reference_source.selected_concepts {
        framed.field("selected-concept").text(concept);
    }
    framed.field("system-extension-profile-ref").text(&profile.system_extension_profile_ref);
    framed.field("placement-profile-ref").text(&profile.placement_profile_ref);
    framed.field("delivery-profile-ref").text(&profile.delivery_profile_ref);
    framed.field("durable-state-profile-ref").text(&profile.durable_state_profile_ref);
    framed.field("time-profile-ref").text(&profile.time_profile_ref);
    framed.field("resource-profile-ref").text(&profile.resource_profile_ref);
    framed.field("supervision-profile-ref").text(&profile.supervision_profile_ref);
    framed.field("authority-profile-ref").text(&profile.authority_profile_ref);
    framed.field("evidence-profile-ref").text(&profile.evidence_profile_ref);
    framed.number("idle-after-ticks", profile.idle_after_ticks);
    framed.number("maximum-drain-items", u64::from(profile.maximum_drain_items));
    framed = hash_survival_matrix(framed, &profile.survival);
    for non_claim in &profile.non_claims {
        framed.field("non-claim").text(non_claim);
    }
    let digest = framed.finish();
    debug_assert!(crate::fabric::valid_blake3_ref(&digest));
    debug_assert_ne!(digest, profile.profile_id);
    digest
}

#[must_use]
pub fn identify_entity_state(state: &EntityLedger) -> String {
    let mut framed = crate::shared::FramedHasher::new(STATE_IDENTITY_DOMAIN);
    framed.field("schema").text(&state.schema);
    framed.field("actor-key-ref").text(&state.actor_key_ref);
    framed.field("profile-ref").text(&state.profile_ref);
    framed.field("system-extension-manifest-ref").text(&state.system_extension_manifest_ref);
    framed.field("placement-ref").text(&state.placement_ref);
    framed.number("extension-generation", state.extension_generation);
    framed.number("lifecycle-sequence", state.lifecycle_sequence);
    framed.number("revision", state.revision);
    framed.field("phase").text(state.phase.as_str());
    framed.optional_text("checkpoint-ref", state.checkpoint_ref.as_deref());
    framed.optional_text("durable-state-ref", state.durable_state_ref.as_deref());
    framed.optional_text("active-wake-ref", state.active_wake_ref.as_deref());
    framed.optional_text("unknown-effect-ref", state.unknown_effect_ref.as_deref());
    framed.number("mailbox-revision", state.mailbox_revision);
    framed.number("last-activity-tick", state.last_activity_tick);
    for reference in &state.completed_event_refs {
        framed.field("completed-event-ref").text(reference);
    }
    for (operation_id, operation) in &state.applied_operations {
        framed.field("operation-id").text(operation_id);
        framed.field("operation-request-ref").text(&operation.request_ref);
        framed.field("operation-ref").text(&operation.operation_ref);
        framed.field("operation-kind").text(&operation.operation_kind);
    }
    let digest = framed.finish();
    debug_assert!(crate::fabric::valid_blake3_ref(&digest));
    debug_assert_ne!(digest, state.actor_key_ref);
    digest
}

#[must_use]
pub fn identify_entity_request(request: &EntityCall) -> String {
    let mut framed = crate::shared::FramedHasher::new(REQUEST_IDENTITY_DOMAIN);
    framed.field("schema").text(&request.schema);
    framed.field("operation-id").text(&request.operation_id);
    framed.field("actor-key-ref").text(&request.actor_key_ref);
    framed.field("placement-ref").text(&request.placement_ref);
    framed.number("extension-generation", request.extension_generation);
    framed.number("expected-lifecycle-sequence", request.expected_lifecycle_sequence);
    framed.number("logical-tick", request.logical_tick);
    framed = hash_admission(framed, &request.admission);
    framed = hash_operation(framed, &request.operation);
    framed.finish()
}

#[must_use]
pub fn identify_entity_wake(reason: &WakeReason) -> String {
    let framed = crate::shared::FramedHasher::new(WAKE_IDENTITY_DOMAIN);
    hash_wake(framed, reason).finish()
}

#[must_use]
pub fn identify_entity_operation(request_ref: &str, operation: &EntityOperation) -> String {
    let mut framed = crate::shared::FramedHasher::new(OPERATION_IDENTITY_DOMAIN);
    framed.field("request-ref").text(request_ref);
    hash_operation(framed, operation).finish()
}

#[derive(Clone, Copy, Debug)]
pub struct EntityEffectDigestInput<'a> {
    pub request_ref: &'a str,
    pub ordinal: u64,
    pub kind: EntityEffectIntentKind,
    pub actor_key_ref: &'a str,
    pub profile_ref: &'a str,
    pub system_extension_manifest_ref: &'a str,
    pub placement_ref: &'a str,
    pub extension_generation: u64,
    pub lifecycle_sequence: u64,
    pub wake_ref: Option<&'a str>,
    pub subject_ref: Option<&'a str>,
}

#[must_use]
pub fn identify_entity_effect(input: EntityEffectDigestInput<'_>) -> String {
    let mut framed = crate::shared::FramedHasher::new(EFFECT_IDENTITY_DOMAIN);
    framed.field("request-ref").text(input.request_ref);
    framed.number("ordinal", input.ordinal);
    framed.field("kind").text(input.kind.as_str());
    framed.field("actor-key-ref").text(input.actor_key_ref);
    framed.field("profile-ref").text(input.profile_ref);
    framed.field("system-extension-manifest-ref").text(input.system_extension_manifest_ref);
    framed.field("placement-ref").text(input.placement_ref);
    framed.number("extension-generation", input.extension_generation);
    framed.number("lifecycle-sequence", input.lifecycle_sequence);
    framed.optional_text("wake-ref", input.wake_ref);
    framed.optional_text("subject-ref", input.subject_ref);
    framed.finish()
}

fn hash_survival_matrix(
    mut framed: crate::shared::FramedHasher,
    matrix: &EntitySurvivalMatrix,
) -> crate::shared::FramedHasher {
    framed.field("survival-schema").text(&matrix.schema);
    framed.number("survival-version", u64::from(matrix.profile_version));
    for rule in &matrix.rules {
        framed.field("survival-class").text(rule.class.as_str());
        framed.field("survival-disposition").text(rule.disposition.as_str());
    }
    framed
}

fn hash_admission(
    mut framed: crate::shared::FramedHasher,
    admission: &EntityAdmissionFacts,
) -> crate::shared::FramedHasher {
    framed.field("admission-profile-ref").text(&admission.profile_ref);
    framed
        .field("admission-system-extension-manifest-ref")
        .text(&admission.system_extension_manifest_ref);
    framed.field("authority-ref").text(&admission.authority_ref);
    framed.field("resource-ref").text(&admission.resource_ref);
    framed.field("adapter-ref").text(&admission.adapter_ref);
    framed.boolean("policy-current", admission.policy_current);
    framed.boolean("capability-current", admission.capability_current);
    framed.boolean("placement-current", admission.placement_current);
    framed.boolean("generation-current", admission.generation_current);
    framed.boolean("resources-admitted", admission.resources_admitted);
    framed.boolean("adapter-admitted", admission.adapter_admitted);
    framed
}

fn hash_operation(mut framed: crate::shared::FramedHasher, operation: &EntityOperation) -> crate::shared::FramedHasher {
    let kind = operation.kind();
    debug_assert!(!kind.is_empty());
    debug_assert!(kind.is_ascii());
    framed.field("operation-kind").text(kind);
    match operation {
        EntityOperation::Wake { reason } => return hash_wake(framed, reason),
        EntityOperation::StartSucceeded { wake_ref } => framed.field("wake-ref").text(wake_ref),
        EntityOperation::IdleSleep {
            checkpoint_ref,
            pending_mailbox_items,
            unresolved_effects,
        } => {
            framed.field("checkpoint-ref").text(checkpoint_ref);
            framed.number("pending-mailbox-items", u64::from(*pending_mailbox_items));
            framed.number("unresolved-effects", u64::from(*unresolved_effects));
        }
        EntityOperation::BeginDrain | EntityOperation::Stop => {}
        EntityOperation::DrainSucceeded {
            checkpoint_ref,
            remaining_items,
        } => {
            framed.field("checkpoint-ref").text(checkpoint_ref);
            framed.number("remaining-items", u64::from(*remaining_items));
        }
        EntityOperation::Degrade { failure_ref } | EntityOperation::RecoveryFailed { failure_ref } => {
            framed.field("failure-ref").text(failure_ref);
        }
        EntityOperation::BeginRecovery { checkpoint_ref } => framed.field("checkpoint-ref").text(checkpoint_ref),
        EntityOperation::RecoverySucceeded {
            checkpoint_ref,
            restored_classes,
            durable_state_ref,
        } => {
            framed.field("checkpoint-ref").text(checkpoint_ref);
            for class in restored_classes {
                framed.field("restored-class").text(class.as_str());
            }
            framed.field("durable-state-ref").text(durable_state_ref);
        }
        EntityOperation::CompleteDelivery {
            delivery_item_ref,
            delivery_token_ref,
            semantic_event_ref,
            semantic_commit_ref,
        } => {
            framed.field("delivery-item-ref").text(delivery_item_ref);
            framed.field("delivery-token-ref").text(delivery_token_ref);
            framed.field("semantic-event-ref").text(semantic_event_ref);
            framed.field("semantic-commit-ref").text(semantic_commit_ref);
        }
        EntityOperation::RecordUnknownEffect { effect_ref } => framed.field("effect-ref").text(effect_ref),
        EntityOperation::ResolveUnknownEffect {
            effect_ref,
            resolution_ref,
            checkpoint_ref,
        } => {
            framed.field("effect-ref").text(effect_ref);
            framed.field("resolution-ref").text(resolution_ref);
            framed.field("checkpoint-ref").text(checkpoint_ref);
        }
    }
    framed
}

fn hash_wake(mut framed: crate::shared::FramedHasher, reason: &WakeReason) -> crate::shared::FramedHasher {
    framed.field("wake-kind").text(reason.kind());
    match reason {
        WakeReason::Message {
            delivery_item_ref,
            delivery_token_ref,
        } => {
            framed.field("delivery-item-ref").text(delivery_item_ref);
            framed.field("delivery-token-ref").text(delivery_token_ref);
        }
        WakeReason::Timer { timer_ref } => framed.field("timer-ref").text(timer_ref),
        WakeReason::Connection { connection_ref } => framed.field("connection-ref").text(connection_ref),
        WakeReason::Operator { operator_request_ref } => {
            framed.field("operator-request-ref").text(operator_request_ref)
        }
    }
    framed
}
