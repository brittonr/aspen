//! A real `ScopedLiveReplica` for the fast-path service tests: node A of the raft test group, with
//! the live executor, its effect ports, and its `ReplicaLedger`, over in-memory durability, time,
//! application, and control ports and a Raft transport that holds every envelope for the test.
//!
//! Its two followers are the pure base kernel: each envelope the leader sends is applied to the
//! follower's state and the follower's replies go back through the scoped replica's
//! `handle_event`. The three-endpoint live cluster (`raft::live_cluster`) is private to the raft
//! module and needs Iroh listeners and process workspaces, while a fast-path shell sees exactly one
//! replica, so one scoped leader with kernel followers is the closest real harness to drive it.

pub(super) mod ports;

use crate::fabric_consistency::fastpath::shell::BaseReplica;

type Envelope = crate::fabric_consistency::raft::ReplicaMessageEnvelope;
type Event = crate::fabric_consistency::raft::ReplicaEvent;
type Effect = crate::fabric_consistency::raft::ReplicaEffect;
type State = crate::fabric_consistency::raft::ReplicaState;
type Group = crate::fabric_consistency::Group;
type Ports = crate::fabric_consistency::raft::ReplicaPortBundle<
    ports::Quiet,
    ports::Outbox,
    ports::Quiet,
    ports::Quiet,
    ports::Quiet,
>;
pub(super) type Replica = crate::fabric_consistency::raft::ScopedLiveReplica<Ports>;
type Descriptor = molten_fastpath_core::acceleration::blueprint::ProfileDescriptor;
type Decision = molten_fastpath_core::acceleration::compose::SelectionDecision;
type Outcome = molten_fastpath_core::acceleration::tether::NormalizedOutcome;
type Operation = crate::fabric_consistency::fastpath::shell::FastPathOperation;
type Mode = crate::fabric_consistency::fastpath::SelectionMode;
pub(super) type Service =
    crate::fabric_consistency::fastpath::shell::FastPathRuntime<ports::Recording, super::FixedRoute, super::Fifo>;

pub(super) const LEADER: &str = "node-a";
const MAX_ROUTING_ROUNDS: usize = 16;
const INBOX_CAPACITY: usize = 1;
/// The health and resource sampling interval of every service the tests start.
pub(super) const SAMPLE_INTERVAL: std::time::Duration = std::time::Duration::from_millis(1);

/// A fresh node-state root whose storage namespace a test reads as often as it needs.
pub(super) struct Storage {
    root: molten_node_host::node_state::DirectoryRoot,
    _temporary: cap_tempfile::TempDir,
}

impl Storage {
    pub(super) fn new() -> Self {
        let temporary = cap_tempfile::tempdir(cap_std::ambient_authority()).expect("temporary node root");
        let root = molten_node_host::node_state::DirectoryRoot::from_dir(temporary.try_clone().expect("clone root"));
        root.create_layout().expect("node state layout");
        Self {
            root,
            _temporary: temporary,
        }
    }

    pub(super) fn scope(&self) -> molten_node_host::node_state::Scope {
        self.root
            .namespace(molten_node_host::node_state::NamespaceKind::Storage)
            .expect("storage namespace")
    }

    /// Whether the fast-acceptance table's file exists in the storage namespace.
    pub(super) fn has_table(&self) -> bool {
        crate::fabric_consistency::raft::FastViewTable::exists(&self.scope()).expect("table probe")
    }
}

fn group() -> Group {
    crate::fabric_consistency::raft::tests::active_group()
}

fn start_plan(group: &Group, bindings: Vec<String>) -> crate::fabric_consistency::raft::ReplicaStartPlan {
    let state = crate::fabric_consistency::raft::tests::started_state(group, LEADER);
    let timer_ref = state.active_election_timer_ref.clone();
    let voters = state.membership.voter_count().expect("an admitted static voter count");
    let production_admission_ref = crate::fabric_consistency::raft::production_admission_decision_for(voters)
        .expect("production decision")
        .receipt_ref;
    crate::fabric_consistency::raft::ReplicaStartPlan {
        state,
        service_id: group.service_id.clone(),
        application_manifest_ref: group.application_manifest_ref.clone(),
        initial_effects: vec![
            Effect::PersistHardState {
                term: crate::fabric_consistency::raft::INITIAL_TERM,
                voted_for: None,
                is_recovery_required: false,
            },
            Effect::ArmElectionTimer { timer_ref },
        ],
        port_binding_refs: bindings,
        production_admitted: false,
        production_admission_ref,
    }
}

fn identity(
    plan: &crate::fabric_consistency::raft::ReplicaStartPlan,
) -> crate::fabric_consistency::raft::ReplicaRuntimePortIdentity {
    let profile = &plan.state.profile;
    crate::fabric_consistency::raft::ReplicaRuntimePortIdentity {
        service_id: plan.service_id.clone(),
        service_generation: profile.service_generation,
        group_binding_ref: profile.group_binding_ref.clone(),
        application_manifest_ref: plan.application_manifest_ref.clone(),
        protocol_ref: profile.protocol_ref.clone(),
        durable_log_ref: profile.durable_log_ref.clone(),
        snapshot_store_ref: profile.snapshot_store_ref.clone(),
        timer_profile_ref: profile.timer_profile_ref.clone(),
        entropy_profile_ref: profile.entropy_profile_ref.clone(),
        membership_ref: plan.state.membership.membership_ref.clone(),
        placement_ref: profile.placement_ref.clone(),
        fencing_ref: profile.fencing_ref.clone(),
        supervision_ref: profile.supervision_ref.clone(),
        resource_profile_ref: profile.resource_profile_ref.clone(),
        fabric_binding_refs: plan.port_binding_refs.clone(),
    }
}

/// The group's static voters.
pub(super) fn voters() -> std::collections::BTreeSet<String> {
    crate::fabric_consistency::raft::tests::started_state(&group(), LEADER)
        .membership
        .voters
        .into_iter()
        .collect()
}

/// The scoped leader and its two kernel followers.
pub(super) struct ReplicaSet {
    pub(super) leader: Replica,
    followers: std::collections::BTreeMap<String, State>,
}

impl ReplicaSet {
    /// Start node A and elect it leader of the first term.
    pub(super) async fn elected() -> Self {
        Self::elected_in(group()).await
    }

    /// Start node A of `group`, three or five static voters, and elect it leader of the first term.
    pub(super) async fn elected_in(group: Group) -> Self {
        let bindings = (0..molten_raft_core::admission::REQUIRED_REPLICA_PORT_COUNT)
            .map(|index| super::test_ref(&format!("cluster-fabric-binding-{index}")))
            .collect();
        let plan = start_plan(&group, bindings);
        let adapters = crate::fabric_consistency::raft::ReplicaAdapterSet {
            durability: ports::Quiet,
            transport: ports::Outbox::default(),
            time: ports::Quiet,
            application: ports::Quiet,
            control: ports::Quiet,
        };
        let ports = Ports::new(identity(&plan), adapters).expect("bound port bundle");
        let (_events, inbox) = tokio::sync::mpsc::channel(INBOX_CAPACITY);
        let followers = plan
            .state
            .membership
            .voters
            .iter()
            .filter(|voter| voter.as_str() != LEADER)
            .map(|voter| (voter.clone(), crate::fabric_consistency::raft::tests::started_state(&group, voter)))
            .collect();
        let leader = Replica::start(plan, ports, inbox).await.expect("scoped live replica");
        let mut cluster = Self { leader, followers };
        let timer_ref = cluster.leader.state().active_election_timer_ref.clone();
        let _election = cluster.leader.handle_event(Event::ElectionTimeout { timer_ref }).await;
        cluster.route().await;
        assert_eq!(cluster.leader.state().role, crate::fabric_consistency::raft::ReplicaRole::Leader);
        cluster
    }

    /// Deliver the leader's envelopes to its followers and their replies back, until quiet.
    pub(super) async fn route(&mut self) {
        for _ in 0..MAX_ROUTING_ROUNDS {
            let held = std::mem::take(&mut self.leader.ports_mut().transport.held);
            if held.is_empty() {
                return;
            }
            for envelope in held {
                for reply in self.follow(envelope) {
                    let _outcome = self.leader.handle_event(Event::Message { envelope: reply }).await;
                }
            }
        }
        assert!(self.leader.ports().transport.held.is_empty(), "the cluster must quiesce");
    }

    fn follow(&mut self, envelope: Envelope) -> Vec<Envelope> {
        let Some(follower) = self.followers.get_mut(&envelope.to) else {
            return Vec::new();
        };
        let transition = crate::fabric_consistency::raft::apply_replica_event(follower, Event::Message { envelope })
            .expect("follower step");
        *follower = transition.next;
        transition
            .effects
            .into_iter()
            .filter_map(|effect| {
                if let Effect::Send { envelope } = effect {
                    Some(envelope)
                } else {
                    None
                }
            })
            .collect()
    }

    /// Propose `operation` on the original path with no shell and replicate it.
    pub(super) async fn commit(
        &mut self,
        operation: &Operation,
    ) -> crate::fabric_consistency::fastpath::shell::ProposalReceipt {
        let proposal = crate::fabric_consistency::fastpath::shell::OriginProposal {
            request_ref: crate::fabric_consistency::fastpath::shell::request_ref(&operation.operation)
                .expect("request ref"),
            command_ref: operation.operation.command_ref.clone(),
            command_schema_ref: operation.command.command_schema_ref.clone(),
        };
        let receipt = self.leader.propose_base(&proposal).await;
        self.route().await;
        receipt
    }

    /// The request refs of the committed client entries, in log order.
    pub(super) fn committed(&self) -> Vec<String> {
        let state = self.leader.state();
        state
            .log
            .iter()
            .filter(|entry| entry.index <= state.commit_index && !entry.is_leader_noop())
            .map(|entry| entry.request_ref.clone())
            .collect()
    }
}

/// The fixture descriptor under `selection` on `environment`, over exactly the group's voters.
pub(super) fn descriptor(selection: Mode, environment: &str) -> Descriptor {
    let decision = crate::fabric_consistency::raft::production_admission_decision().expect("production decision");
    let mut descriptor = super::super::fixtures::descriptor(&decision.descriptor_ref, selection);
    descriptor.environment.environment_ref = environment.to_owned();
    descriptor.topology.replicas = voters();
    descriptor
}

/// Composite admission of `descriptor` against its matching group through the registered port.
pub(super) fn admit(descriptor: &Descriptor) -> Decision {
    super::super::fixtures::admit(descriptor, &crate::fabric_consistency::fastpath::RegisteredBaseProduction)
}

/// Start a service for `decision` beside `replica`, on `storage` and the recorded `wire`.
pub(super) fn start(
    decision: &Decision,
    descriptor: Descriptor,
    replica: &Replica,
    bound: (&Storage, &ports::Recording),
) -> Service {
    let ports = ports(descriptor, bound, super::FixedRoute::fast(), std::time::Instant::now);
    Service::start(decision, replica, ports).expect("fast-path service start")
}

/// The ports of a service on `storage` and the recorded `wire`, routed by `router`, whose time
/// port reads `clock`.
pub(super) fn ports<R>(
    descriptor: Descriptor,
    (storage, wire): (&Storage, &ports::Recording),
    router: R,
    clock: fn() -> std::time::Instant,
) -> crate::fabric_consistency::fastpath::shell::FastPathBindings<ports::Recording, R, super::Fifo> {
    crate::fabric_consistency::fastpath::shell::FastPathBindings {
        descriptor,
        service_profile_ref: super::test_ref("cluster-service-profile"),
        storage: storage.scope(),
        transport: wire.clone(),
        router,
        buffer: super::Fifo::default(),
        clock,
        sample_interval: SAMPLE_INTERVAL,
    }
}

/// Submit `operation` through `service` and drive the service and the cluster until it resolves.
pub(super) async fn submit(service: &mut Service, cluster: &mut ReplicaSet, operation: Operation) -> Outcome {
    let client = service.client();
    let pending = tokio::spawn(async move { client.submit(operation).await });
    for _ in 0..MAX_ROUTING_ROUNDS {
        tokio::task::yield_now().await;
        if pending.is_finished() {
            break;
        }
        service.step(&mut cluster.leader).await.expect("service step");
        cluster.route().await;
    }
    assert!(pending.is_finished(), "the submission must resolve");
    pending.await.expect("submission task")
}
