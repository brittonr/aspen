//! A deterministic three- or five-voter cohort for rebuild scenarios: explicit timeouts and
//! heartbeats, FIFO delivery that drops traffic to or from stopped members, and a record of every
//! effect each member planned.

#[derive(Clone, Copy)]
pub(super) struct ProposalLabel<'a>(pub(super) &'a str);

use super::*;

pub(super) const NODES: [&str; MAX_STATIC_VOTER_COUNT] = [NODE_A, NODE_B, NODE_C, NODE_D, NODE_E];
/// Deliveries one settle may take: far above any scenario's message count, so a loop shows up.
const MAX_DELIVERIES: usize = 512;

pub(super) struct Cohort {
    pub voters: StaticVoterCount,
    pub nodes: std::collections::BTreeMap<String, ReplicaState>,
    pub in_flight: std::collections::VecDeque<ReplicaMessageEnvelope>,
    pub stopped: std::collections::BTreeSet<String>,
    /// Every effect each member planned, in order.
    pub planned: std::collections::BTreeMap<String, Vec<ReplicaEffect>>,
}

impl Cohort {
    pub(super) fn started(voters: StaticVoterCount) -> Self {
        let nodes = NODES[..voters.voter_total()]
            .iter()
            .map(|node| ((*node).to_owned(), voter_in(node, voters)))
            .collect();
        Self {
            voters,
            nodes,
            in_flight: std::collections::VecDeque::new(),
            stopped: std::collections::BTreeSet::new(),
            planned: std::collections::BTreeMap::new(),
        }
    }

    /// A cohort whose every member starts over an empty Raft namespace, so in its rebuild: the
    /// operator's full-cohort start. Each member's round is its own.
    pub(super) fn started_empty(voters: StaticVoterCount) -> Self {
        let mut cohort = Self::started(voters);
        for node in cohort.members() {
            cohort.wipe(node);
        }
        cohort
    }

    pub(super) fn node(&self, node: &str) -> &ReplicaState {
        &self.nodes[node]
    }

    /// Apply `event` at `node`, which must accept it; queue its sends and record its effects.
    pub(super) fn apply(&mut self, node: &str, event: ReplicaEvent) -> ReplicaTransition {
        self.try_apply(node, event).expect("the kernel accepts the event")
    }

    /// Apply `event` at `node`; a refused step changes nothing, as in the live executor.
    pub(super) fn try_apply(&mut self, node: &str, event: ReplicaEvent) -> crate::denial::Result<ReplicaTransition> {
        let transition = apply_replica_event(&self.nodes[node], event)?;
        self.nodes.insert(node.to_owned(), transition.next.clone());
        self.planned.entry(node.to_owned()).or_default().extend(transition.effects.iter().cloned());
        for effect in &transition.effects {
            if let ReplicaEffect::Send { envelope } = effect {
                self.in_flight.push_back(envelope.clone());
            }
        }
        Ok(transition)
    }

    pub(super) fn timeout(&mut self, node: &str) -> ReplicaTransition {
        let timer_ref = self.nodes[node].active_election_timer_ref.clone();
        self.apply(node, ReplicaEvent::ElectionTimeout { timer_ref })
    }

    pub(super) fn heartbeat(&mut self, node: &str) -> ReplicaTransition {
        self.apply(node, ReplicaEvent::HeartbeatTimeout)
    }

    pub(super) fn propose(&mut self, node: &str, label: ProposalLabel<'_>) -> ReplicaTransition {
        let label = label.0;
        self.apply(node, ReplicaEvent::Propose {
            request_ref: test_ref(&format!("{label}-request")),
            command_ref: test_ref(&format!("{label}-command")),
            command_schema_ref: test_ref("rebuild-schema"),
        })
    }

    /// Deliver every queued message in order, and every message those deliveries send, dropping
    /// traffic to or from a stopped member. Every delivery must be accepted.
    pub(super) fn settle(&mut self) {
        for _ in 0..MAX_DELIVERIES {
            let Some(envelope) = self.in_flight.pop_front() else {
                return;
            };
            if self.stopped.contains(&envelope.to) || self.stopped.contains(&envelope.from) {
                continue;
            }
            let to = envelope.to.clone();
            self.apply(&to, ReplicaEvent::Message { envelope });
        }
        panic!("the cohort did not settle within {MAX_DELIVERIES} deliveries");
    }

    /// `node` loses every durable byte and restarts empty, so in its rebuild. Messages already in
    /// flight stay deliverable.
    pub(super) fn wipe(&mut self, node: &str) {
        let empty = voter_in(node, self.voters);
        let round = test_ref(&format!("{node}-rebuild-round"));
        let rebuilding = crate::transition::begin_rebuild(&empty, RebuildCause::EmptyStart, round, &TestIdentity)
            .expect("an empty member begins its rebuild");
        self.nodes.insert(node.to_owned(), rebuilding);
        self.planned.remove(node);
    }

    /// `node` restarts as an ordinary voter on a store that lacks everything it acknowledged: a
    /// restore from a stale backup, or an empty start without the shell's rebuild entry.
    pub(super) fn restore_as_voter(&mut self, node: &str) {
        self.nodes.insert(node.to_owned(), voter_in(node, self.voters));
        self.planned.remove(node);
    }

    /// The members this cohort runs, first `count` of them in order.
    pub(super) fn members(&self) -> Vec<&'static str> {
        NODES[..self.voters.voter_total()].to_vec()
    }

    /// Whether `node` granted any vote since it last restarted.
    pub(super) fn granted_a_vote(&self, node: &str) -> bool {
        self.planned.get(node).is_some_and(|effects| {
            effects.iter().any(|effect| {
                matches!(effect, ReplicaEffect::Send {
                    envelope: ReplicaMessageEnvelope {
                        message: Message::VoteResponse { granted: true, .. },
                        ..
                    }
                })
            })
        })
    }

    /// Whether `node` granted any pre-vote since it last restarted.
    pub(super) fn granted_a_pre_vote(&self, node: &str) -> bool {
        self.planned.get(node).is_some_and(|effects| {
            effects.iter().any(|effect| {
                matches!(effect, ReplicaEffect::Send {
                    envelope: ReplicaMessageEnvelope {
                        message: Message::PreVoteResponse { granted: true, .. },
                        ..
                    }
                })
            })
        })
    }

    /// `leader` stops, and every other member's shell reports that its leader contact lapsed, so
    /// leader stickiness no longer holds the group to it.
    pub(super) fn lose_leader(&mut self, leader: &str) {
        self.stopped.insert(leader.to_owned());
        for node in self.members().into_iter().filter(|node| *node != leader) {
            self.apply(node, ReplicaEvent::LeaderContactLapsed);
        }
    }

    /// Whether `node` sent any acknowledgement (append, read or snapshot) since it last restarted.
    pub(super) fn acknowledged(&self, node: &str) -> bool {
        self.planned.get(node).is_some_and(|effects| {
            effects.iter().any(|effect| {
                matches!(effect, ReplicaEffect::Send { envelope } if matches!(envelope.message,
                    Message::AppendResponse { .. }
                        | Message::ReadAcknowledgement { .. }
                        | Message::SnapshotResponse { .. }))
            })
        })
    }

    pub(super) fn is_rebuilding(&self, node: &str) -> bool {
        matches!(self.nodes[node].rejoin, ReplicaRejoin::Rebuilding(_))
    }

    pub(super) fn fence_term(&self, node: &str) -> Option<u64> {
        match &self.nodes[node].rejoin {
            ReplicaRejoin::Rebuilding(rebuild) => rebuild.fence_term(),
            ReplicaRejoin::Voter | ReplicaRejoin::Recovering(_) | ReplicaRejoin::VoteFenced { .. } => None,
        }
    }
}
