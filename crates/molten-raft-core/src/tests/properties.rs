//! Bounded Hegel properties over drawn schedules of a three- or five-voter group: timeouts, leader
//! contact lapses, heartbeats, proposals, reads, and peer messages delivered, reordered,
//! duplicated, or dropped.

use super::*;

const MAX_STEPS: u64 = 48;
const MAX_IN_FLIGHT: usize = 32;
const NODES: [&str; MAX_STATIC_VOTER_COUNT] = [NODE_A, NODE_B, NODE_C, NODE_D, NODE_E];

/// One drawn scheduler decision.
#[derive(Debug, Clone, Copy)]
#[octet::sealed_enum]
enum Step {
    ElectionTimeout(usize),
    Lapse(usize),
    Heartbeat(usize),
    Propose(usize),
    Read(usize),
    Deliver(usize),
    Duplicate(usize),
    Drop(usize),
}

fn draw_step(tc: &hegel::TestCase) -> Step {
    let kind = tc.draw(hegel::generators::integers::<u8>().min_value(0).max_value(7));
    let target = tc.draw(hegel::generators::integers::<usize>().min_value(0).max_value(MAX_IN_FLIGHT - 1));
    // Drawn over the largest group; `Group::step` reduces it into the group it runs on.
    let node = tc.draw(hegel::generators::integers::<usize>().min_value(0).max_value(NODES.len() - 1));
    match kind {
        0 => Step::ElectionTimeout(node),
        1 => Step::Heartbeat(node),
        2 => Step::Propose(node),
        3 => Step::Read(node),
        4 => Step::Deliver(target),
        5 => Step::Duplicate(target),
        6 => Step::Lapse(node),
        _ => Step::Drop(target),
    }
}

fn draw_schedule(tc: &hegel::TestCase) -> Vec<Step> {
    let step_count = tc.draw(hegel::generators::integers::<u64>().min_value(1).max_value(MAX_STEPS));
    (0..step_count).map(|_| draw_step(tc)).collect()
}

/// The group, the envelopes in flight, and every step's input and outcome as the kernel returned
/// it.
struct Group {
    voters: StaticVoterCount,
    nodes: Vec<ReplicaState>,
    in_flight: Vec<ReplicaMessageEnvelope>,
    inputs: Vec<(ReplicaState, ReplicaEvent)>,
    trace: Vec<crate::denial::Result<ReplicaTransition>>,
    proposals: u64,
}

impl Group {
    fn started(voters: StaticVoterCount) -> Self {
        Self {
            voters,
            nodes: NODES[..voters.voter_total()].iter().map(|node| voter_in(node, voters)).collect(),
            in_flight: Vec::new(),
            inputs: Vec::new(),
            trace: Vec::new(),
            proposals: 0,
        }
    }

    fn run(voters: StaticVoterCount, schedule: &[Step]) -> Self {
        let mut group = Self::started(voters);
        for step in schedule {
            group.step(*step);
        }
        group
    }

    /// The group member a drawn node index selects; draws range over the largest group.
    fn member(&self, node: usize) -> usize {
        node.checked_rem(self.voters.voter_total()).unwrap_or_default()
    }

    fn step(&mut self, step: Step) {
        let (node, event) = match step {
            Step::ElectionTimeout(node) => (self.member(node), ReplicaEvent::ElectionTimeout {
                timer_ref: self.nodes[self.member(node)].active_election_timer_ref.clone(),
            }),
            Step::Lapse(node) => (self.member(node), ReplicaEvent::LeaderContactLapsed),
            Step::Heartbeat(node) => (self.member(node), ReplicaEvent::HeartbeatTimeout),
            Step::Propose(node) => (self.member(node), self.proposal()),
            Step::Read(node) => (self.member(node), ReplicaEvent::Read {
                request_ref: test_ref(&format!("property-read-{}", self.trace.len())),
                mode: ReadMode::Linearizable,
            }),
            Step::Deliver(_) | Step::Duplicate(_) | Step::Drop(_) => {
                let Some(envelope) = self.take(step) else {
                    return;
                };
                let node = NODES.iter().position(|node| *node == envelope.to).expect("envelope to a voter");
                (node, ReplicaEvent::Message { envelope })
            }
        };
        self.inputs.push((self.nodes[node].clone(), event.clone()));
        let outcome = apply_replica_event(&self.nodes[node], event);
        if let Ok(transition) = &outcome {
            self.nodes[node] = transition.next.clone();
            self.send(transition);
        }
        assert!(node < self.nodes.len());
        self.trace.push(outcome);
        assert_eq!(self.inputs.len(), self.trace.len());
    }

    fn proposal(&mut self) -> ReplicaEvent {
        self.proposals += 1;
        ReplicaEvent::Propose {
            request_ref: test_ref(&format!("property-request-{}", self.proposals)),
            command_ref: test_ref(&format!("property-command-{}", self.proposals)),
            command_schema_ref: test_ref("property-schema"),
        }
    }

    /// The envelope a delivery step selects; a drop step discards it and selects nothing.
    fn take(&mut self, step: Step) -> Option<ReplicaMessageEnvelope> {
        match step {
            Step::Deliver(target) => Some(self.in_flight.remove(target.checked_rem(self.in_flight.len())?)),
            Step::Duplicate(target) => self.in_flight.get(target.checked_rem(self.in_flight.len())?).cloned(),
            Step::Drop(target) => {
                self.in_flight.remove(target.checked_rem(self.in_flight.len())?);
                None
            }
            Step::ElectionTimeout(_) | Step::Lapse(_) | Step::Heartbeat(_) | Step::Propose(_) | Step::Read(_) => None,
        }
    }

    fn send(&mut self, transition: &ReplicaTransition) {
        for effect in &transition.effects {
            if let ReplicaEffect::Send { envelope } = effect {
                if self.in_flight.len() == MAX_IN_FLIGHT {
                    self.in_flight.remove(0);
                }
                self.in_flight.push(envelope.clone());
            }
        }
    }
}

// r[verify molten.consensus.no_std_raft_and_reliability_kernels]
#[hegel::test(test_cases = 64)]
fn hegel_identical_schedules_yield_identical_states_and_effect_plans(tc: hegel::TestCase) {
    let schedule = draw_schedule(&tc);
    for voters in StaticVoterCount::ALL {
        let first = Group::run(voters, &schedule);
        let second = Group::run(voters, &schedule);
        assert_eq!(first.trace, second.trace, "the kernel is a function of its inputs");
        assert_eq!(first.nodes, second.nodes);
        assert_eq!(first.in_flight, second.in_flight);
    }
}

// r[verify molten.consensus.no_std_raft_and_reliability_kernels]
// r[verify molten.fabric_consistency.live_raft]
#[hegel::test(test_cases = 64)]
fn hegel_schedules_keep_one_leader_per_term_and_agree_on_committed_entries(tc: hegel::TestCase) {
    assert_one_leader_per_term_and_agreement(StaticVoterCount::Three, &draw_schedule(&tc));
}

// r[verify molten.consensus.live_raft_static_voter_counts]
#[hegel::test(test_cases = 64)]
fn hegel_five_voter_schedules_keep_one_leader_per_term_and_agree_on_committed_entries(tc: hegel::TestCase) {
    assert_one_leader_per_term_and_agreement(StaticVoterCount::Five, &draw_schedule(&tc));
}

// r[verify molten.consensus.raft_pre_vote]
#[hegel::test(test_cases = 64)]
fn hegel_a_pre_vote_never_changes_persistent_state(tc: hegel::TestCase) {
    let schedule = draw_schedule(&tc);
    for voters in StaticVoterCount::ALL {
        let group = Group::run(voters, &schedule);
        for ((before, event), outcome) in group.inputs.iter().zip(&group.trace) {
            if let Ok(transition) = outcome {
                assert_pre_vote_step_persists_nothing(before, event, transition);
            }
        }
    }
}

/// The durable part of a replica: what a hard-state, log, commit or snapshot write records.
fn persistent(state: &ReplicaState) -> (u64, Option<&str>, &[ReplicatedEntry], u64, Option<&ReplicaSnapshot>) {
    (
        state.current_term,
        state.voted_for.as_deref(),
        &state.log,
        state.commit_index,
        state.snapshot.as_ref(),
    )
}

/// An election timeout, a lapse, a pre-vote and a pre-vote response change no persistent state and
/// plan no write, except the grant that completes a quorum: it starts the real election in the
/// next term with a vote for itself.
fn assert_pre_vote_step_persists_nothing(before: &ReplicaState, event: &ReplicaEvent, transition: &ReplicaTransition) {
    let message = match event {
        ReplicaEvent::Message { envelope } if envelope.message.is_pre_vote() => Some(&envelope.message),
        ReplicaEvent::ElectionTimeout { .. } | ReplicaEvent::LeaderContactLapsed => None,
        _ => return,
    };
    if let Some(Message::PreVote { .. }) = message {
        assert_eq!(&transition.next, before, "answering a pre-vote changes no state");
    }
    if is_quorum_grant(before, message) {
        assert_eq!(transition.next.role, ReplicaRole::Candidate, "a quorum of grants starts the election");
        assert_eq!(transition.next.current_term, before.current_term + NEXT_TERM_STEP);
        assert_eq!(transition.next.voted_for.as_deref(), Some(before.node_id.as_str()));
        return;
    }
    assert_eq!(persistent(&transition.next), persistent(before), "{event:?} changed persistent state");
    let writes = transition.effects.iter().find(|effect| {
        matches!(
            effect,
            ReplicaEffect::PersistHardState { .. }
                | ReplicaEffect::PersistEntries { .. }
                | ReplicaEffect::FlushLog { .. }
                | ReplicaEffect::PersistCommit { .. }
                | ReplicaEffect::PersistSnapshot { .. }
        )
    });
    assert_eq!(writes, None, "{event:?} planned a write");
}

/// Whether `message` is a new grant for `state`'s open round that completes a quorum.
fn is_quorum_grant(state: &ReplicaState, message: Option<&Message>) -> bool {
    let (
        Some(round),
        Some(Message::PreVoteResponse {
            term,
            voter_id,
            round_ref,
            granted: true,
            ..
        }),
    ) = (&state.pre_vote, message)
    else {
        return false;
    };
    let is_current = round.term == *term && round.round_ref == *round_ref;
    is_current && !round.grants.contains(voter_id) && round.grants.len() + 1 == state.membership.quorum_count()
}

fn assert_one_leader_per_term_and_agreement(voters: StaticVoterCount, schedule: &[Step]) {
    let mut group = Group::started(voters);
    let mut leaders = std::collections::BTreeMap::<u64, String>::new();
    for step in schedule {
        group.step(*step);
        for node in group.nodes.iter().filter(|node| node.role == ReplicaRole::Leader) {
            let leader = leaders.entry(node.current_term).or_insert_with(|| node.node_id.clone());
            assert_eq!(leader, &node.node_id, "two leaders in term {}", node.current_term);
        }
        assert_committed_prefixes_agree(&group.nodes);
    }
}

/// Every index both replicas have committed holds the same entry in both logs.
fn assert_committed_prefixes_agree(nodes: &[ReplicaState]) {
    let pairs = nodes
        .iter()
        .enumerate()
        .flat_map(|(position, left)| nodes[position + 1..].iter().map(move |right| (left, right)));
    for (left, right) in pairs {
        assert_committed_pair_agrees(left, right);
    }
}

fn assert_committed_pair_agrees(left: &ReplicaState, right: &ReplicaState) {
    let committed = left.commit_index.min(right.commit_index);
    let shared = left
        .log
        .iter()
        .filter(|entry| entry.index <= committed)
        .filter_map(|entry| right.log.iter().find(|other| other.index == entry.index).map(|other| (entry, other)));
    for (entry, other) in shared {
        assert_eq!(entry, other, "committed index {} diverges", entry.index);
    }
}
