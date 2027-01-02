//! Pure live-cluster replica plan builders shared by fresh and recovered startup.

#![cfg(test)]

use super::*;

pub(super) struct ProfileRefs<'a> {
    pub(super) protocol_ref: &'a str,
    pub(super) durable_log_ref: &'a str,
    pub(super) snapshot_store_ref: &'a str,
    pub(super) timer_profile_ref: &'a str,
    pub(super) entropy_profile_ref: &'a str,
    pub(super) supervision_ref: &'a str,
}

pub(super) fn bind_state_profile(state: &mut ReplicaState, refs: ProfileRefs<'_>) {
    state.profile.protocol_ref = refs.protocol_ref.to_string();
    state.profile.durable_log_ref = refs.durable_log_ref.to_string();
    state.profile.snapshot_store_ref = refs.snapshot_store_ref.to_string();
    state.profile.timer_profile_ref = refs.timer_profile_ref.to_string();
    state.profile.entropy_profile_ref = refs.entropy_profile_ref.to_string();
    state.profile.supervision_ref = refs.supervision_ref.to_string();
}

pub(super) fn runtime_identity(
    group: &crate::fabric_consistency::Group,
    state: &ReplicaState,
    fabric_binding_refs: Vec<String>,
) -> ReplicaRuntimePortIdentity {
    ReplicaRuntimePortIdentity {
        service_id: group.service_id.clone(),
        service_generation: state.profile.service_generation,
        group_binding_ref: state.profile.group_binding_ref.clone(),
        application_manifest_ref: group.application_manifest_ref.clone(),
        protocol_ref: state.profile.protocol_ref.clone(),
        durable_log_ref: state.profile.durable_log_ref.clone(),
        snapshot_store_ref: state.profile.snapshot_store_ref.clone(),
        timer_profile_ref: state.profile.timer_profile_ref.clone(),
        entropy_profile_ref: state.profile.entropy_profile_ref.clone(),
        membership_ref: state.membership.membership_ref.clone(),
        placement_ref: state.profile.placement_ref.clone(),
        fencing_ref: state.profile.fencing_ref.clone(),
        supervision_ref: state.profile.supervision_ref.clone(),
        resource_profile_ref: state.profile.resource_profile_ref.clone(),
        fabric_binding_refs,
    }
}

pub(super) fn startup(
    group: &crate::fabric_consistency::Group,
    state: ReplicaState,
    port_binding_refs: Vec<String>,
) -> ReplicaStartPlan {
    let timer_ref = state.active_election_timer_ref.clone();
    debug_assert!(!timer_ref.is_empty());
    debug_assert!(!group.service_id.is_empty());
    ReplicaStartPlan {
        state,
        service_id: group.service_id.clone(),
        application_manifest_ref: group.application_manifest_ref.clone(),
        initial_effects: vec![
            ReplicaEffect::PersistHardState {
                term: INITIAL_TERM,
                voted_for: None,
                is_recovery_required: false,
            },
            ReplicaEffect::ArmElectionTimer { timer_ref },
        ],
        port_binding_refs,
        production_admitted: false,
        production_admission_ref: crate::fabric_consistency::raft::production_admission_decision()
            .expect("production decision")
            .receipt_ref,
    }
}
