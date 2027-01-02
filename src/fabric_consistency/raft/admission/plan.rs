use super::*;

pub const LIVE_RAFT_ALGORITHM_PROFILE: &str = molten_coordination_core::roster::CONSENSUS_PROFILE_RAFT;
pub const LIVE_RAFT_IMPLEMENTATION_PROFILE: &str = molten_coordination_core::roster::LIVE_RAFT_IMPLEMENTATION_ID;

pub(crate) const REQUIRED_REPLICA_PORTS: [(&str, &str); molten_raft_core::admission::REQUIRED_REPLICA_PORT_COUNT] = [
    (
        crate::fabric_transport::FABRIC_TRANSPORT_PORT_ID,
        crate::fabric_transport::FABRIC_TRANSPORT_PORT_VERSION,
    ),
    (
        crate::fabric_durability::FABRIC_DURABLE_LOG_PORT_ID,
        crate::fabric_durability::FABRIC_DURABILITY_PORT_VERSION,
    ),
    (
        crate::fabric_durability::FABRIC_SNAPSHOT_PORT_ID,
        crate::fabric_durability::FABRIC_DURABILITY_PORT_VERSION,
    ),
    (crate::fabric_time::FABRIC_TIMER_PORT_ID, crate::fabric_time::FABRIC_TIME_PORT_VERSION),
    (crate::fabric_time::FABRIC_ENTROPY_PORT_ID, crate::fabric_time::FABRIC_TIME_PORT_VERSION),
    (
        crate::fabric_membership::FABRIC_MEMBERSHIP_PORT_ID,
        crate::fabric_membership::FABRIC_MEMBERSHIP_PORT_VERSION,
    ),
    (
        crate::fabric_membership::FABRIC_PLACEMENT_PORT_ID,
        crate::fabric_membership::FABRIC_MEMBERSHIP_PORT_VERSION,
    ),
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ReplicaPortBinding {
    pub port_id: String,
    pub version: String,
    pub implementation_profile: String,
    pub binding_ref: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ReplicaStartInput {
    pub group: crate::fabric_consistency::Group,
    pub node_id: String,
    pub membership: super::StaticMembership,
    pub profile: super::ReplicaProfile,
    pub port_bindings: Vec<ReplicaPortBinding>,
}

/// Admit a replica start: the group binding and fabric port cohort here, then the kernel's
/// profile, membership, and initial-state admission. Production status comes from the live Raft
/// production-admission decision receipt, which denies until an operator admits an environment.
// r[impl molten.fabric_consistency.live_service_ports]
// r[impl molten.fabric_consistency.production_admission_consumers]
pub(crate) fn plan_live_replica_start(input: ReplicaStartInput) -> crate::failures::Result<super::ReplicaStartPlan> {
    let voter_count = validate_group(&input.group, &input.profile)?;
    molten_raft_core::admission::validate_profile(&input.profile, voter_count).map_err(super::replica_failure)?;
    let membership = molten_raft_core::admission::validate_membership(
        &input.node_id,
        input.membership,
        &molten_raft_core::admission::MembershipBinding {
            membership_ref: &input.group.membership_ref,
            config_epoch: input.group.config_epoch,
            voter_count,
        },
    )
    .map_err(super::replica_failure)?;
    let port_bindings = validate_port_bindings(input.port_bindings)?;
    let port_binding_refs = port_bindings.into_iter().map(|binding| binding.binding_ref).collect();
    debug_assert_eq!(input.profile.group_binding_ref, input.group.binding_ref);
    let state = molten_raft_core::admission::initial_state(
        input.node_id,
        membership,
        input.profile,
        &super::CanonicalReplicaIdentity,
    )
    .map_err(super::replica_failure)?;
    let initial_effects = molten_raft_core::admission::initial_effects(&state).map_err(super::replica_failure)?;
    let production = super::production_admission_decision_for(voter_count)?;
    debug_assert!(!production.receipt_ref.is_empty());
    Ok(super::ReplicaStartPlan {
        state,
        service_id: input.group.service_id,
        application_manifest_ref: input.group.application_manifest_ref,
        initial_effects,
        port_binding_refs,
        production_admitted: production.is_admitted(),
        production_admission_ref: production.receipt_ref,
    })
}

/// Admit the group binding a replica starts under; returns the static voter count its engine
/// implementation profile binds.
pub(super) fn validate_group(
    group: &crate::fabric_consistency::Group,
    profile: &super::ReplicaProfile,
) -> crate::failures::Result<super::StaticVoterCount> {
    validate_group_integrity(group)?;
    if group.lifecycle != crate::fabric_consistency::GroupLifecycle::Active {
        return Err(crate::failures::Failure::invalid_harness(
            "live Raft startup requires an active consistency group",
        ));
    }
    let voter_count = super::implementation_voter_count(&group.engine_implementation_profile)
        .filter(|_| group.engine_algorithm_profile == LIVE_RAFT_ALGORITHM_PROFILE)
        .ok_or_else(|| {
            crate::failures::Failure::invalid_harness(
                "live Raft startup requires the exact admitted algorithm and implementation profile",
            )
        })?;
    if profile.group_binding_ref != group.binding_ref {
        return Err(crate::failures::Failure::invalid_harness(
            "live Raft profile uses a substituted consistency-group binding",
        ));
    }
    if profile.service_generation != group.service_generation {
        return Err(crate::failures::Failure::invalid_harness("live Raft profile uses a stale service generation"));
    }
    let is_placement_bound =
        profile.placement_ref == group.placement_ref && profile.resource_profile_ref == group.resource_profile_ref;
    let is_fencing_bound = profile.fencing_ref == group.fencing_ref && profile.fencing_epoch == group.fencing_epoch;
    if !is_placement_bound || !is_fencing_bound {
        return Err(crate::failures::Failure::invalid_harness(
            "live Raft profile placement, fencing, or resource binding does not match the group",
        ));
    }
    debug_assert_eq!(group.lifecycle, crate::fabric_consistency::GroupLifecycle::Active);
    debug_assert_eq!(profile.group_binding_ref, group.binding_ref);
    Ok(voter_count)
}

pub(super) fn validate_group_integrity(group: &crate::fabric_consistency::Group) -> crate::failures::Result<()> {
    let input = crate::fabric_consistency::GroupInput {
        group_id: group.group_id.clone(),
        extension_id: group.extension_id.clone(),
        service_id: group.service_id.clone(),
        service_generation: group.service_generation,
        application_manifest_ref: group.application_manifest_ref.clone(),
        engine_algorithm_profile: group.engine_algorithm_profile.clone(),
        engine_implementation_profile: group.engine_implementation_profile.clone(),
        membership_ref: group.membership_ref.clone(),
        config_epoch: group.config_epoch,
        placement_ref: group.placement_ref.clone(),
        fencing_ref: group.fencing_ref.clone(),
        fencing_epoch: group.fencing_epoch,
        resource_profile_ref: group.resource_profile_ref.clone(),
        policy_refs: group.policy_refs.clone(),
        non_claims: group.non_claims.clone(),
        supported_read_modes: group.supported_read_modes.clone(),
        max_command_bytes: group.max_command_bytes,
        max_in_flight_operations: group.max_in_flight_operations,
    };
    let expected_value = crate::fabric_consistency::canonical::binding_value(&input, group.lifecycle);
    let expected_ref = crate::codec::canonical_hash(&expected_value)?;
    if group.value != expected_value || group.binding_ref != expected_ref {
        return Err(crate::failures::Failure::invalid_harness(
            "live Raft consistency-group binding failed canonical integrity validation",
        ));
    }
    debug_assert_eq!(group.binding_ref, expected_ref);
    debug_assert!(!expected_ref.is_empty());
    Ok(())
}
