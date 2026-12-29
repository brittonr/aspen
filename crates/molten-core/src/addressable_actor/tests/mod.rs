#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
mod boundaries;
mod lifecycle;
mod mesh;

use super::*;

const IDLE_AFTER_TICKS: u64 = 5;
const MAXIMUM_DRAIN_ITEMS: u32 = 16;
const WAKE_TICK: u64 = 10;
const SLEEP_TICK: u64 = 20;
const STATUS_LIMIT: usize = 1;

fn reference(label: &str) -> String {
    format!("blake3:{}", blake3::hash(label.as_bytes()).to_hex())
}

fn profile() -> AddressableActorProfile {
    AddressableActorProfile {
        schema: ACTOR_PROFILE_SCHEMA.to_string(),
        profile_id: "addressable-actor-v1".to_string(),
        profile_version: ADDRESSABLE_ACTOR_PROFILE_VERSION,
        reference_source: ActorReferenceSource {
            repository: RIVET_ACTORS_REPOSITORY.to_string(),
            revision: RIVET_ACTORS_REVISION.to_string(),
            license: RIVET_ACTORS_LICENSE.to_string(),
            selected_concepts: vec![
                "keyed-addressability".to_string(),
                "generation-fenced-runtime".to_string(),
                "sleep-intent-and-rewake-separation".to_string(),
                "persisted-state-and-scheduled-events".to_string(),
                "runtime-and-durable-survival-separation".to_string(),
            ],
        },
        system_extension_profile_ref: reference("system-extension-profile"),
        placement_profile_ref: reference("placement-profile"),
        delivery_profile_ref: reference("delivery-profile"),
        durable_state_profile_ref: reference("durable-state-profile"),
        time_profile_ref: reference("time-profile"),
        resource_profile_ref: reference("resource-profile"),
        supervision_profile_ref: reference("supervision-profile"),
        authority_profile_ref: reference("authority-profile"),
        evidence_profile_ref: reference("evidence-profile"),
        idle_after_ticks: IDLE_AFTER_TICKS,
        maximum_drain_items: MAXIMUM_DRAIN_ITEMS,
        survival: standard_actor_survival_matrix(),
        non_claims: required_addressable_actor_non_claims(),
    }
}

fn state(profile: &AddressableActorProfile) -> ActorState {
    ActorState::dormant(
        reference("actor-key"),
        identify_addressable_actor_profile(profile),
        reference("system-extension-manifest"),
        reference("placement"),
        ADDRESSABLE_ACTOR_INITIAL_GENERATION,
    )
}

fn admission(state: &ActorState) -> ActorAdmissionFacts {
    ActorAdmissionFacts {
        profile_ref: state.profile_ref.clone(),
        system_extension_manifest_ref: state.system_extension_manifest_ref.clone(),
        authority_ref: reference("authority"),
        resource_ref: reference("resource"),
        adapter_ref: reference("adapter"),
        policy_current: true,
        capability_current: true,
        placement_current: true,
        generation_current: true,
        resources_admitted: true,
        adapter_admitted: true,
    }
}

fn request(state: &ActorState, operation_id: &str, logical_tick: u64, operation: ActorOperation) -> ActorRequest {
    ActorRequest {
        schema: ACTOR_REQUEST_SCHEMA.to_string(),
        operation_id: operation_id.to_string(),
        actor_key_ref: state.actor_key_ref.clone(),
        placement_ref: state.placement_ref.clone(),
        extension_generation: state.extension_generation,
        expected_lifecycle_sequence: state.lifecycle_sequence,
        logical_tick,
        admission: admission(state),
        operation,
    }
}

fn message_wake() -> WakeReason {
    WakeReason::Message {
        delivery_item_ref: reference("delivery-item"),
        delivery_token_ref: reference("delivery-token"),
    }
}
