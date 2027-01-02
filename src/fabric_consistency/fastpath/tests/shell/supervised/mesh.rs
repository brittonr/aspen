//! Three real fast-path services beside three pure base-kernel replicas of the raft test group,
//! over one in-memory fast-path wire. Each replica steps the real `molten-raft-core` transition,
//! and the base envelopes are delivered by the test, so a fast commit, the original-path commit,
//! the recovery, and every service effect run end to end on the scripted time port.

use crate::fabric_consistency::fastpath::shell::BaseReplica;

type State = crate::fabric_consistency::raft::ReplicaState;
type Envelope = crate::fabric_consistency::raft::ReplicaMessageEnvelope;
type Event = crate::fabric_consistency::raft::ReplicaEvent;
type Effect = crate::fabric_consistency::raft::ReplicaEffect;
type Frame = crate::fabric_consistency::fastpath::shell::FastPathFrame;
type Descriptor = molten_fastpath_core::acceleration::blueprint::ProfileDescriptor;
type Decision = molten_fastpath_core::acceleration::compose::SelectionDecision;
type Outcome = molten_fastpath_core::acceleration::tether::NormalizedOutcome;
type Operation = crate::fabric_consistency::fastpath::shell::FastPathOperation;
type Queues = std::rc::Rc<std::cell::RefCell<std::collections::BTreeMap<String, std::collections::VecDeque<Frame>>>>;
pub(in super::super) type PeerRuntime<R> =
    crate::fabric_consistency::fastpath::shell::FastPathRuntime<PeerWire, R, super::super::Fifo>;

const MAX_ROUNDS: usize = 16;
const MAX_BASE_ROUNDS: usize = 32;

/// A pure base-kernel replica: every event applies through the real Raft transition, and the
/// envelopes it sends wait for the mesh to deliver them.
pub(in super::super) struct KernelReplica {
    pub(in super::super) state: State,
    outbox: Vec<Envelope>,
}

impl KernelReplica {
    fn apply(&mut self, event: Event) {
        let Ok(transition) = crate::fabric_consistency::raft::apply_replica_event(&self.state, event) else {
            return;
        };
        self.state = transition.next;
        debug_assert!(!self.state.node_id.is_empty());
        debug_assert!(self.state.current_term >= 1 || self.state.commit_index == 0);
        self.outbox.extend(transition.effects.into_iter().filter_map(|effect| match effect {
            Effect::Send { envelope } => Some(envelope),
            Effect::PersistHardState { .. }
            | Effect::PersistRebuildMarker { .. }
            | Effect::PersistEntries { .. }
            | Effect::FlushLog { .. }
            | Effect::PersistCommit { .. }
            | Effect::PersistSnapshot { .. }
            | Effect::ArmElectionTimer { .. }
            | Effect::ArmHeartbeatTimer
            | Effect::RestoreApplicationSnapshot { .. }
            | Effect::ApplyCommitted { .. }
            | Effect::ProposalOutcome { .. }
            | Effect::ReadOutcome { .. }
            | Effect::LifecycleChanged { .. } => None,
        }));
    }
}

impl crate::fabric_consistency::fastpath::shell::BaseReplica for KernelReplica {
    fn base_state(&self) -> &State {
        &self.state
    }

    fn propose_base<'a>(
        &'a mut self,
        proposal: &'a crate::fabric_consistency::fastpath::shell::OriginProposal,
    ) -> crate::fabric_consistency::fastpath::shell::OriginProposeFuture<'a> {
        Box::pin(async move {
            self.apply(Event::Propose {
                request_ref: proposal.request_ref.clone(),
                command_ref: proposal.command_ref.clone(),
                command_schema_ref: proposal.command_schema_ref.clone(),
            });
            crate::fabric_consistency::fastpath::shell::proposal_receipt(&self.state, &proposal.request_ref)
        })
    }
}

/// One node's end of the in-memory fast-path wire.
#[derive(Clone)]
pub(in super::super) struct PeerWire {
    id: String,
    queues: Queues,
}

impl crate::fabric_consistency::fastpath::shell::FastPathTransport for PeerWire {
    fn send_frame<'a>(
        &'a mut self,
        frame: &'a Frame,
    ) -> crate::fabric_consistency::fastpath::shell::FastPathSendFuture<'a> {
        self.queues.borrow_mut().entry(frame.to.clone()).or_default().push_back(frame.clone());
        Box::pin(async { Ok(()) })
    }

    fn receive_frame(&mut self) -> crate::failures::Result<Option<Frame>> {
        Ok(self.queues.borrow_mut().get_mut(&self.id).and_then(std::collections::VecDeque::pop_front))
    }
}

pub(in super::super) struct PeerGroup<R> {
    pub(in super::super) replicas: std::collections::BTreeMap<String, KernelReplica>,
    pub(in super::super) services: std::collections::BTreeMap<String, PeerRuntime<R>>,
    /// Each service's storage root, kept alive for the mesh's lifetime.
    _storages: std::collections::BTreeMap<String, super::super::cluster::Storage>,
}

impl<R: crate::fabric_consistency::fastpath::shell::FastPathRouter> PeerGroup<R> {
    /// Elect node A of the three-voter group, then start a service for `decision` on `descriptor`
    /// beside every replica, each routed by `router(node)` and timed by the scripted time port.
    pub(in super::super) fn start(decision: &Decision, descriptor: &Descriptor, router: impl Fn(&str) -> R) -> Self {
        let group = crate::fabric_consistency::raft::tests::active_group();
        let mut replicas: std::collections::BTreeMap<String, KernelReplica> = super::super::cluster::voters()
            .into_iter()
            .map(|id| {
                let state = crate::fabric_consistency::raft::tests::started_state(&group, &id);
                (id, KernelReplica {
                    state,
                    outbox: Vec::new(),
                })
            })
            .collect();
        let leader = replicas.get_mut(super::super::cluster::LEADER).expect("node A");
        let timer_ref = leader.state.active_election_timer_ref.clone();
        leader.apply(Event::ElectionTimeout { timer_ref });
        let queues = Queues::default();
        let mut mesh = Self {
            replicas,
            services: std::collections::BTreeMap::new(),
            _storages: std::collections::BTreeMap::new(),
        };
        mesh.route_base();
        for id in super::super::cluster::voters() {
            let storage = super::super::cluster::Storage::new();
            let ports = crate::fabric_consistency::fastpath::shell::FastPathBindings {
                descriptor: descriptor.clone(),
                service_profile_ref: super::super::test_ref("mesh-service-profile"),
                storage: storage.scope(),
                transport: PeerWire {
                    id: id.clone(),
                    queues: queues.clone(),
                },
                router: router(&id),
                buffer: super::super::Fifo::default(),
                clock: super::rig::scripted_clock,
                sample_interval: super::super::cluster::SAMPLE_INTERVAL,
            };
            let replica = mesh.replicas.get(&id).expect("replica");
            let service = PeerRuntime::start(decision, replica, ports).expect("mesh service start");
            mesh.services.insert(id.clone(), service);
            mesh._storages.insert(id, storage);
        }
        debug_assert_eq!(mesh.services.len(), mesh.replicas.len());
        debug_assert!(!mesh.services.is_empty());
        mesh
    }

    pub(in super::super) fn leader(&self) -> &PeerRuntime<R> {
        self.services.get(super::super::cluster::LEADER).expect("leader service")
    }

    pub(in super::super) fn leader_mut(&mut self) -> &mut PeerRuntime<R> {
        self.services.get_mut(super::super::cluster::LEADER).expect("leader service")
    }

    /// Deliver base envelopes between the replicas until none is in flight.
    fn route_base(&mut self) {
        for _ in 0..MAX_BASE_ROUNDS {
            let envelopes: Vec<Envelope> =
                self.replicas.values_mut().flat_map(|replica| std::mem::take(&mut replica.outbox)).collect();
            if envelopes.is_empty() {
                return;
            }
            for envelope in envelopes {
                if let Some(target) = self.replicas.get_mut(&envelope.to) {
                    target.apply(Event::Message { envelope });
                }
            }
        }
    }

    /// Step every service beside its replica, replicate, and let the leader heartbeat so every
    /// follower learns the commit index.
    pub(in super::super) async fn round(&mut self) {
        for (id, service) in &mut self.services {
            let replica = self.replicas.get_mut(id).expect("replica");
            service.step(replica).await.expect("mesh service step");
        }
        self.route_base();
        if let Some(leader) = self.replicas.get_mut(super::super::cluster::LEADER) {
            leader.apply(Event::HeartbeatTimeout);
        }
        self.route_base();
    }

    pub(in super::super) async fn settle(&mut self) {
        for _ in 0..MAX_ROUNDS {
            self.round().await;
        }
    }

    /// Submit `operation` through the leader's service and run rounds until it resolves, moving
    /// the scripted time port by `per_round` each round.
    pub(in super::super) async fn submit(&mut self, operation: Operation, per_round: std::time::Duration) -> Outcome {
        let client = self.leader().client();
        let pending = tokio::spawn(async move { client.submit(operation).await });
        for _ in 0..MAX_ROUNDS {
            tokio::task::yield_now().await;
            if pending.is_finished() {
                break;
            }
            super::rig::advance(per_round);
            self.round().await;
        }
        assert!(pending.is_finished(), "the submission must resolve");
        pending.await.expect("submission task")
    }

    /// The leader's committed state.
    pub(in super::super) fn leader_state(&self) -> &State {
        self.replicas.get(super::super::cluster::LEADER).expect("leader replica").base_state()
    }
}
