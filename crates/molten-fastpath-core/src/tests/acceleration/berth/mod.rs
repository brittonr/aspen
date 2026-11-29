//! Static three- and five-replica service profiles: each admits only over the live base its voter
//! count runs and the exact Raft replica it declares, and each denies every unsupported capability.

pub(super) mod fixtures;

type Binding = fixtures::Binding;
type Capability = fixtures::Capability;
type Decision = fixtures::Decision;
type Issue = fixtures::Issue;
type CapabilityMutation = fn(&mut crate::acceleration::blueprint::CapabilityScope);
type ReplicaMutation = fn(&mut fixtures::Replica);
type ServiceMutation = fn(&mut fixtures::Service);

const THREE: usize = fixtures::THREE;
const FIVE: usize = fixtures::FIVE;

// r[verify molten.consensus.fast_path_acceleration.compatibility]
#[test]
fn three_and_five_replica_services_admit_over_their_own_live_base() {
    for (node_count, base) in [
        (THREE, crate::acceleration::blueprint::LIVE_RAFT_IMPLEMENTATION_PROFILE),
        (FIVE, crate::acceleration::blueprint::LIVE_RAFT_FIVE_VOTER_IMPLEMENTATION_PROFILE),
    ] {
        let decision = fixtures::admit_declared(node_count, |_| {});
        let Decision::Admitted(composite) = &decision else {
            panic!("{node_count}-replica service did not admit: {decision:?}");
        };
        assert_eq!(composite.base.implementation_profile, base);
        assert_eq!(composite.membership, fixtures::replica(node_count).voters);
        assert_eq!(composite.quorums, crate::tests::support::quorums(node_count));
    }
}

// r[verify molten.consensus.fast_path_acceleration.compatibility]
#[test]
fn a_descriptor_over_the_other_voter_count_base_is_a_wrong_base() {
    for (node_count, other) in [(THREE, FIVE), (FIVE, THREE)] {
        let mut descriptor = super::fixtures::descriptor(node_count);
        descriptor.base = super::fixtures::base_identity_for(other);
        descriptor.fallback = crate::acceleration::blueprint::FallbackPolicy::OriginalPath {
            base_implementation_profile: super::fixtures::base_profile(other).to_owned(),
        };
        let mut group = super::fixtures::group(node_count);
        group.base.identity = descriptor.base.clone();
        fixtures::assert_denied(&super::fixtures::admit(&descriptor, &group), Issue::WrongBase);
        let mut profile = fixtures::service(node_count);
        profile.replica.implementation_profile = super::fixtures::base_profile(other).to_owned();
        let mut running = fixtures::replica(node_count);
        running.implementation_profile = profile.replica.implementation_profile.clone();
        let decision = fixtures::admit(&profile, &descriptor, &running);
        fixtures::assert_denied(&decision, Issue::ServiceBinding(Binding::BaseMismatch));
    }
}

// r[verify molten.consensus.fast_path_acceleration.nonclaims]
#[test]
fn both_services_deny_each_unsupported_capability() {
    let mutations: [(CapabilityMutation, Capability); 7] = [
        (
            |scope| scope.membership = crate::acceleration::blueprint::MembershipMode::Dynamic,
            Capability::DynamicMembership,
        ),
        (|scope| scope.leadership_transfer = true, Capability::LeadershipTransfer),
        (
            |scope| scope.fault_model = crate::acceleration::blueprint::FaultModel::Byzantine,
            Capability::ByzantineFaults,
        ),
        (|scope| scope.interactive_transactions = true, Capability::InteractiveTransactions),
        (|scope| scope.cross_group_atomicity = true, Capability::CrossGroupAtomicity),
        (
            |scope| _ = scope.command_classes.insert(crate::acceleration::blueprint::CommandClass::Range),
            Capability::CommandClass,
        ),
        (
            |scope| _ = scope.read_modes.insert(crate::acceleration::blueprint::ReadMode::LeaseLocal),
            Capability::ReadMode,
        ),
    ];
    for node_count in [THREE, FIVE] {
        for (mutate, capability) in mutations {
            let mut descriptor = super::fixtures::descriptor(node_count);
            mutate(&mut descriptor.capabilities);
            let decision = fixtures::admit(&fixtures::service(node_count), &descriptor, &fixtures::replica(node_count));
            fixtures::assert_denied(&decision, Issue::UnsupportedCapability(capability));
        }
    }
}

// r[verify molten.consensus.fast_path_acceleration.nonclaims]
#[test]
fn a_dynamic_running_or_declared_membership_denies() {
    for node_count in [THREE, FIVE] {
        let dynamic = crate::acceleration::blueprint::MembershipMode::Dynamic;
        let running = fixtures::admit_running(node_count, |replica| replica.membership = dynamic);
        let declared = fixtures::admit_declared(node_count, |profile| profile.replica.membership = dynamic);
        for decision in [running, declared] {
            fixtures::assert_denied(&decision, Issue::UnsupportedCapability(Capability::DynamicMembership));
        }
    }
}

// r[verify molten.consensus.fast_path_acceleration.nonclaims]
#[test]
fn a_service_must_declare_every_denied_capability() {
    for node_count in [THREE, FIVE] {
        for capability in crate::acceleration::compose::berth::denied_capabilities() {
            let decision = fixtures::admit_declared(node_count, |profile| _ = profile.denied.remove(capability));
            fixtures::assert_denied(&decision, Issue::ServiceBinding(Binding::DenialUndeclared(*capability)));
        }
    }
}

// r[verify molten.consensus.fast_path_acceleration.compatibility]
#[test]
fn a_running_replica_other_than_the_declared_one_denies() {
    let mutations: [(ReplicaMutation, Binding); 8] = [
        (|replica| replica.implementation_profile = "live-raft-static-7-v1".to_owned(), Binding::BaseMismatch),
        (
            |replica| replica.replica_profile_ref = "blake3:other-profile".to_owned(),
            Binding::ReplicaProfileMismatch,
        ),
        (|replica| replica.group_binding_ref = "blake3:other-group".to_owned(), Binding::GroupBindingMismatch),
        (|replica| replica.placement_ref = "other-placement".to_owned(), Binding::PlacementMismatch),
        (|replica| replica.fencing_ref = "blake3:other-fencing".to_owned(), Binding::FencingMismatch),
        (|replica| replica.membership_ref = "blake3:other-membership".to_owned(), Binding::MembershipMismatch),
        (|replica| _ = replica.voters.insert("node-9".to_owned()), Binding::MembershipMismatch),
        (|replica| replica.config_epoch += 1, Binding::ConfigEpochMismatch),
    ];
    for node_count in [THREE, FIVE] {
        for (mutate, issue) in mutations {
            fixtures::assert_denied(&fixtures::admit_running(node_count, mutate), Issue::ServiceBinding(issue));
        }
    }
}

// r[verify molten.consensus.fast_path_acceleration.compatibility]
#[test]
fn a_declaration_that_misbinds_its_descriptor_denies() {
    let mutations: [(ServiceMutation, Binding); 7] = [
        (|profile| profile.schema = "molten.other.v1".to_owned(), Binding::UnsupportedSchema),
        (|profile| profile.profile_id = " ".to_owned(), Binding::EmptyField("service profile id")),
        (|profile| profile.replica.config_epoch = 0, Binding::EmptyField("replica config epoch")),
        (|profile| profile.selection.generation += 1, Binding::SelectionMismatch),
        (|profile| profile.selection.acceleration.version += 1, Binding::SelectionMismatch),
        (|profile| profile.replica.placement_ref = "other-placement".to_owned(), Binding::PlacementMismatch),
        (|profile| _ = profile.replica.voters.remove("node-1"), Binding::MembershipMismatch),
    ];
    for node_count in [THREE, FIVE] {
        for (mutate, issue) in mutations {
            fixtures::assert_denied(&fixtures::admit_declared(node_count, mutate), Issue::ServiceBinding(issue));
        }
    }
}

// r[verify molten.consensus.fast_path_acceleration.profile]
#[test]
fn a_registry_default_service_selection_is_a_silent_default() {
    let decision = fixtures::admit_declared(FIVE, |profile| {
        profile.selection.source = crate::acceleration::compose::berth::SelectionSource::RegistryDefault;
    });
    fixtures::assert_denied(&decision, Issue::SilentlyDefaulted);
}

/// A binding issue never falls back, even beside an issue that alone would permit fallback.
// r[verify molten.consensus.fast_path_acceleration.compatibility]
#[test]
fn a_misbound_disabled_service_denies_rather_than_falling_back() {
    let mut descriptor = super::fixtures::descriptor(THREE);
    descriptor.enablement = crate::acceleration::blueprint::EnablementPosture::Disabled;
    let bound = fixtures::admit(&fixtures::service(THREE), &descriptor, &fixtures::replica(THREE));
    assert_eq!(bound, Decision::FallbackToBase(vec![Issue::Disabled]));
    let mut running = fixtures::replica(THREE);
    running.placement_ref = "other-placement".to_owned();
    let misbound = fixtures::admit(&fixtures::service(THREE), &descriptor, &running);
    assert_eq!(misbound, Decision::Denied(vec![Issue::Disabled, Issue::ServiceBinding(Binding::PlacementMismatch)]));
}

// r[verify molten.consensus.fast_path_acceleration.production_admission]
#[test]
fn live_and_production_service_selections_deny() {
    for node_count in [THREE, FIVE] {
        for mode in [
            crate::envelope::SelectionMode::Live,
            crate::envelope::SelectionMode::Production,
        ] {
            let mut descriptor = super::fixtures::descriptor(node_count);
            descriptor.environment.selection = mode;
            let decision = fixtures::admit(&fixtures::service(node_count), &descriptor, &fixtures::replica(node_count));
            assert!(matches!(decision, Decision::Denied(_)), "{mode:?}: {decision:?}");
        }
    }
}

// r[verify molten.consensus.no_std_raft_and_reliability_kernels]
#[test]
fn binding_rejections_name_their_family() {
    assert_eq!(
        crate::Rejection::from(Issue::ServiceBinding(Binding::DenialUndeclared(Capability::ReadMode))).to_string(),
        "acceleration-compatibility:service-binding:denial-undeclared:ReadMode"
    );
    assert_eq!(Issue::ServiceBinding(Binding::EmptyField("x")).to_string(), "service-binding:empty-field:x");
}
