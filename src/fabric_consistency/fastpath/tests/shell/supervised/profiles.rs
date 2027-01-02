//! Service profiles at the shell: the three- and five-replica profiles start beside a live Raft
//! replica of their own voter count. Every capability the initial fast path does not support —
//! dynamic membership, leadership transfer, Byzantine faults, interactive transactions,
//! cross-group atomicity, and unsupported command and read classes — is denied explicitly at start
//! on both profiles, as is a profile that leaves a denial undeclared. A denied service opens no
//! table, sends no frame, records its denial as admission evidence, and serves the original path.

type Decision = molten_fastpath_core::acceleration::compose::SelectionDecision;
type Issue = molten_fastpath_core::acceleration::compose::CompatibilityIssue;
type Capability = molten_fastpath_core::acceleration::compose::Capability;
type Scope = molten_fastpath_core::acceleration::blueprint::CapabilityScope;
type Outcome = molten_fastpath_core::acceleration::tether::NormalizedOutcome;
type Payload = molten_fastpath_core::acceleration::ledger::EvidencePayload;
type Admission = molten_fastpath_core::acceleration::ledger::AdmissionOutcome;
type Reason = crate::fabric_consistency::fastpath::shell::InactiveReason;
type Mode = crate::fabric_consistency::fastpath::SelectionMode;
type Descriptor = molten_fastpath_core::acceleration::blueprint::ProfileDescriptor;

const SIZES: [super::rig::Size; 2] = [super::rig::Size::Three, super::rig::Size::Five];
const ENVIRONMENT: &str = "simulation-environment";

type Claim = fn(&mut Scope);

/// Each unsupported capability a descriptor can claim, with the capability that denies it.
fn claims() -> [(Capability, Claim); 7] {
    [
        (Capability::DynamicMembership, |scope| {
            scope.membership = molten_fastpath_core::acceleration::blueprint::MembershipMode::Dynamic;
        }),
        (Capability::LeadershipTransfer, |scope| scope.leadership_transfer = true),
        (Capability::ByzantineFaults, |scope| {
            scope.fault_model = molten_fastpath_core::acceleration::blueprint::FaultModel::Byzantine;
        }),
        (Capability::InteractiveTransactions, |scope| scope.interactive_transactions = true),
        (Capability::CrossGroupAtomicity, |scope| scope.cross_group_atomicity = true),
        (Capability::CommandClass, |scope| {
            scope.command_classes.insert(molten_fastpath_core::acceleration::blueprint::CommandClass::Range);
        }),
        (Capability::ReadMode, |scope| {
            scope.read_modes.insert(molten_fastpath_core::acceleration::blueprint::ReadMode::Stale);
        }),
    ]
}

/// Start a service for `decision` beside `cluster` and check it is an explicit, traffic-free
/// denial carrying `issue` in its status and admission evidence.
fn assert_denied_at_start(
    cluster: &super::super::cluster::ReplicaSet,
    decision: &Decision,
    descriptor: &Descriptor,
    issue: Issue,
) {
    assert!(matches!(decision, Decision::Denied(_)), "{decision:?}");
    let (storage, wire) = (super::super::cluster::Storage::new(), super::super::cluster::ports::Recording::default());
    let service = super::super::cluster::start(decision, descriptor.clone(), &cluster.leader, (&storage, &wire));
    let status = service.status().expect("status");
    assert_eq!(status.inactive_reason, Some(Reason::NotAdmitted));
    assert_eq!(status.admission, Admission::Denied);
    assert!(status.issues.contains(&issue), "{issue} missing from {:?}", status.issues);
    assert!(!status.is_production_admitted);
    assert!(!storage.has_table());
    assert_eq!((wire.sent(), wire.polled()), (0, 0));
    let Some(Payload::Admission(admission)) =
        service.ledger().entries().first().map(|entry| entry.record.payload.clone())
    else {
        panic!("the admission record comes first");
    };
    assert_eq!(admission.outcome, Admission::Denied);
    assert!(admission.issues.contains(&issue));
    assert_eq!(admission.voters.len(), cluster.leader.state().membership.voters.len());
}

// r[verify molten.consensus.fast_path_acceleration.compatibility]
// r[verify molten.consensus.fast_path_acceleration.nonclaims]
#[tokio::test]
async fn every_unsupported_capability_is_denied_at_start_on_both_group_sizes() {
    for size in SIZES {
        let mut cluster = super::super::cluster::ReplicaSet::elected_in(size.group()).await;
        let state = cluster.leader.state().clone();
        for (capability, claim) in claims() {
            let mut descriptor = super::rig::descriptor(size, Mode::DeterministicSimulation, ENVIRONMENT);
            claim(&mut descriptor.capabilities);
            let decision = super::rig::admit_descriptor(&descriptor, &state);
            assert_denied_at_start(&cluster, &decision, &descriptor, Issue::UnsupportedCapability(capability));
        }
        let mut descriptor = super::rig::descriptor(size, Mode::DeterministicSimulation, ENVIRONMENT);
        descriptor.capabilities.leadership_transfer = true;
        let decision = super::rig::admit_descriptor(&descriptor, &state);
        let (storage, wire) =
            (super::super::cluster::Storage::new(), super::super::cluster::ports::Recording::default());
        let mut service = super::super::cluster::start(&decision, descriptor, &cluster.leader, (&storage, &wire));
        let operation = super::rig::submission(&state, super::rig::PutSpec {
            session: "session-a",
            sequence: 1,
            key: "k1",
        });
        let outcome = super::super::cluster::submit(&mut service, &mut cluster, operation).await;
        assert_eq!(outcome, Outcome::Committed, "a denied {size:?} service still serves the original path");
    }
}

// r[verify molten.consensus.fast_path_acceleration.compatibility]
// r[verify molten.consensus.fast_path_acceleration.nonclaims]
#[tokio::test]
async fn a_service_profile_that_leaves_a_denial_undeclared_is_denied() {
    for size in SIZES {
        let cluster = super::super::cluster::ReplicaSet::elected_in(size.group()).await;
        let state = cluster.leader.state().clone();
        let descriptor = super::rig::descriptor(size, Mode::DeterministicSimulation, ENVIRONMENT);
        for capability in molten_fastpath_core::acceleration::compose::berth::denied_capabilities() {
            let mut profile = super::rig::service_profile(&descriptor, &state);
            profile.denied.remove(capability);
            let decision = super::rig::admit(&profile, &descriptor, &state);
            let undeclared =
                molten_fastpath_core::acceleration::compose::berth::BindingIssue::DenialUndeclared(*capability);
            assert_denied_at_start(&cluster, &decision, &descriptor, Issue::ServiceBinding(undeclared));
        }
    }
}

/// The unmodified profiles admit against their own group: the five-replica profile binds the
/// five-voter base and its five voters, with a fast path that no longer needs every replica.
// r[verify molten.consensus.fast_path_acceleration.compatibility]
#[tokio::test]
async fn each_service_profile_binds_a_group_of_its_own_voter_count() {
    for (size, superquorum, is_every_replica_required) in
        [(super::rig::Size::Three, 3, true), (super::rig::Size::Five, 4, false)]
    {
        let cluster = super::super::cluster::ReplicaSet::elected_in(size.group()).await;
        let state = cluster.leader.state().clone();
        let descriptor = super::rig::descriptor(size, Mode::DeterministicSimulation, ENVIRONMENT);
        let Decision::Admitted(composite) = super::rig::admit_descriptor(&descriptor, &state) else {
            panic!("the unmodified {size:?} profile admits");
        };
        let voters: std::collections::BTreeSet<String> = state.membership.voters.iter().cloned().collect();
        assert_eq!(composite.membership, voters);
        assert_eq!(composite.quorums.superquorum, superquorum);
        assert_eq!(composite.quorums.fast_path_requires_every_replica, is_every_replica_required);
        let voter_count = state.membership.voter_count().expect("static voter count");
        let implementation = crate::fabric_consistency::raft::voter_count_implementation_profile(voter_count);
        assert_eq!(composite.base.implementation_profile, implementation);
        let (storage, wire) =
            (super::super::cluster::Storage::new(), super::super::cluster::ports::Recording::default());
        let decision = Decision::Admitted(composite);
        let service = super::super::cluster::start(&decision, descriptor, &cluster.leader, (&storage, &wire));
        let status = service.status().expect("status");
        assert_eq!(status.inactive_reason, Some(Reason::SelectionNotLiveHarness), "simulation never runs live");
        assert_eq!(status.is_every_replica_required, is_every_replica_required);
    }
}

/// A profile of one voter count beside the other's group is denied.
// r[verify molten.consensus.fast_path_acceleration.compatibility]
#[tokio::test]
async fn a_profile_beside_the_other_voter_count_is_denied() {
    for (profile_size, group_size) in [
        (super::rig::Size::Five, super::rig::Size::Three),
        (super::rig::Size::Three, super::rig::Size::Five),
    ] {
        let cluster = super::super::cluster::ReplicaSet::elected_in(group_size.group()).await;
        let state = cluster.leader.state().clone();
        let descriptor = super::rig::descriptor(profile_size, Mode::DeterministicSimulation, ENVIRONMENT);
        let decision = super::rig::admit_descriptor(&descriptor, &state);
        assert_denied_at_start(&cluster, &decision, &descriptor, Issue::WrongMembership);
    }
}

molten_fastpath_core::with_loopback_harness! {
    /// Under the loopback harness the five-replica profile runs live beside a five-voter replica,
    /// bound to all five voters and their derived quorums.
    // r[verify molten.consensus.fast_path_acceleration.compatibility]
    // r[verify molten.consensus.fast_path_acceleration.production_admission]
    #[tokio::test]
    async fn the_five_replica_profile_runs_live_beside_a_five_voter_group() {
        let cluster = super::super::cluster::ReplicaSet::elected_in(super::rig::Size::Five.group()).await;
        let state = cluster.leader.state().clone();
        let environment = molten_fastpath_core::acceleration::verdict::LOOPBACK_EXPERIMENTAL_ENVIRONMENT;
        let descriptor = super::rig::descriptor(super::rig::Size::Five, Mode::ExperimentalLoopbackHarness, environment);
        let decision = super::rig::admit_descriptor(&descriptor, &state);
        assert!(matches!(decision, Decision::Admitted(_)), "{decision:?}");
        let (storage, wire) = (super::super::cluster::Storage::new(), super::super::cluster::ports::Recording::default());
        let service = super::super::cluster::start(&decision, descriptor, &cluster.leader, (&storage, &wire));
        let status = service.status().expect("status");
        assert!(status.is_active, "{status:?}");
        assert!(!status.is_every_replica_required);
        assert!(!status.is_production_admitted);
        let config = service.node().expect("live node").config();
        assert_eq!(config.voters.len(), 5);
        assert_eq!((config.quorums.majority, config.quorums.superquorum), (3, 4));
        assert!(storage.has_table());
    }
}
