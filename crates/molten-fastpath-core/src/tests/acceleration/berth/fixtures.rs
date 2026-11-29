//! Static three- and five-replica service profiles over the shared experimental descriptors, the
//! running Raft replica binding they match, and the service admission call.

const CONFIG_EPOCH: u64 = 1;

pub(super) type Decision = crate::acceleration::compose::AccelerationDecision;
pub(super) type Issue = crate::acceleration::compose::CompatibilityIssue;
pub(super) type Binding = crate::acceleration::compose::berth::BindingIssue;
pub(super) type Capability = crate::acceleration::compose::Capability;
pub(super) type Service = crate::acceleration::compose::berth::ServiceProfile;
pub(in crate::tests::acceleration) type Replica = crate::acceleration::compose::berth::ReplicaBinding;
pub(super) type Blueprint = crate::acceleration::blueprint::AccelerationDescriptor;

pub(super) const THREE: usize = crate::tests::support::THREE_NODES;
pub(super) const FIVE: usize = crate::tests::support::FIVE_NODES;

/// The running replica of a `node_count`-voter group, as its admitted start plan reports it.
pub(in crate::tests::acceleration) fn replica(node_count: usize) -> Replica {
    let descriptor = super::super::fixtures::descriptor(node_count);
    Replica {
        implementation_profile: super::super::fixtures::base_profile(node_count).to_owned(),
        replica_profile_ref: format!("blake3:raft-replica-profile-{node_count}"),
        group_binding_ref: format!("blake3:raft-group-binding-{node_count}"),
        placement_ref: descriptor.topology.placement_ref,
        fencing_ref: format!("blake3:raft-fencing-{node_count}"),
        membership: crate::acceleration::blueprint::MembershipMode::Static,
        membership_ref: format!("blake3:raft-static-membership-{node_count}"),
        config_epoch: CONFIG_EPOCH,
        voters: descriptor.topology.replicas,
    }
}

pub(super) fn service(node_count: usize) -> Service {
    Service {
        schema: crate::acceleration::compose::berth::SERVICE_PROFILE_SCHEMA.to_owned(),
        profile_id: format!("molten-kv-fastpath-{node_count}-replica-service-v1"),
        group_ref: format!("molten-kv-{node_count}-replica-group"),
        selection: crate::acceleration::compose::berth::ManifestSelection {
            acceleration: super::super::fixtures::identity(),
            generation: super::super::fixtures::GENERATION,
            source: crate::acceleration::compose::berth::SelectionSource::GroupManifest,
        },
        replica: replica(node_count),
        denied: crate::acceleration::compose::berth::denied_capabilities().iter().copied().collect(),
    }
}

/// Admit a service profile over `descriptor` against the running replica of its group.
pub(super) fn admit(profile: &Service, descriptor: &Blueprint, running: &Replica) -> Decision {
    let node_count = descriptor.topology.replicas.len();
    let group = super::super::fixtures::group(node_count);
    let catalog = super::super::fixtures::catalog();
    let input = crate::acceleration::compose::berth::ServiceAdmissionInput {
        profile,
        descriptor,
        running,
        group: &group,
        catalog: &catalog,
    };
    crate::acceleration::compose::berth::admit_service(&input, &crate::acceleration::warrant::UnreceiptedBaseProduction)
}

/// Admit the unmodified `node_count` service with one mutation applied to its declaration.
pub(super) fn admit_declared(node_count: usize, mutate: impl FnOnce(&mut Service)) -> Decision {
    let mut profile = service(node_count);
    mutate(&mut profile);
    admit(&profile, &super::super::fixtures::descriptor(node_count), &replica(node_count))
}

/// Admit the unmodified `node_count` service against a running replica with one mutation.
pub(super) fn admit_running(node_count: usize, mutate: impl FnOnce(&mut Replica)) -> Decision {
    let mut running = replica(node_count);
    mutate(&mut running);
    admit(&service(node_count), &super::super::fixtures::descriptor(node_count), &running)
}

pub(super) fn assert_denied(decision: &Decision, issue: Issue) {
    assert!(matches!(decision, Decision::Denied(_)), "expected denial, got {decision:?}");
    assert!(decision.issues().contains(&issue), "missing {issue} in {decision:?}");
    assert!(!decision.emits_fast_path_traffic());
}
