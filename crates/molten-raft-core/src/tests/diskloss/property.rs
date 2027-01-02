//! Bounded Hegel properties over drawn schedules of timeouts, heartbeats, proposals and deliveries
//! (reordered, duplicated, dropped): after one member is wiped, or from a cohort whose members all
//! start empty, there is one leader per term and every committed entry stays; a rebuilding member
//! never votes, never leads, starts no election and acknowledges nothing before its fence; it is
//! admitted from a fence only once a fence-term commit covers its log; and an empty-start cohort
//! still elects a leader and admits every member once its messages flow.

use super::*;

const MAX_STEPS: u64 = 48;
/// Deliveries one drawn settle step takes, each checked like a drawn delivery.
const SETTLE_DELIVERIES: usize = 48;
/// Rounds of the fair suffix that must elect a leader and admit every member.
const CONVERGENCE_ROUNDS: usize = 4;
/// Heartbeats a leader sends per round: one commits its entries, the next carries that commit.
const ROUND_HEARTBEATS: usize = 2;
/// Deliveries one drain may take: far above any round's message count, so a loop shows up.
const MAX_DRAIN_DELIVERIES: usize = 4_096;

#[derive(Debug, Clone, Copy)]
#[octet::sealed_enum]
enum Step {
    Timeout(usize),
    Heartbeat(usize),
    Propose(usize),
    Deliver(usize),
    Duplicate(usize),
    Drop(usize),
    Settle,
}

fn draw_schedule(tc: &hegel::TestCase) -> Vec<Step> {
    let step_count = tc.draw(hegel::generators::integers::<u64>().min_value(1).max_value(MAX_STEPS));
    (0..step_count)
        .map(|_| {
            let kind = tc.draw(hegel::generators::integers::<u8>().min_value(0).max_value(6));
            let target = tc.draw(hegel::generators::integers::<usize>().min_value(0).max_value(63));
            match kind {
                0 => Step::Timeout(target),
                1 => Step::Heartbeat(target),
                2 => Step::Propose(target),
                3 => Step::Deliver(target),
                4 => Step::Duplicate(target),
                5 => Step::Drop(target),
                _ => Step::Settle,
            }
        })
        .collect()
}

/// Every entry ever committed by any member, and the one leader of every term ever led.
#[derive(Default)]
struct History {
    committed: std::collections::BTreeMap<u64, ReplicatedEntry>,
    leaders: std::collections::BTreeMap<u64, String>,
}

impl History {
    fn observe(&mut self, cohort: &Cohort) {
        for node in cohort.nodes.values() {
            if node.role == ReplicaRole::Leader {
                let leader = self.leaders.entry(node.current_term).or_insert_with(|| node.node_id.clone());
                assert_eq!(leader, &node.node_id, "two leaders in term {}", node.current_term);
            }
            for entry in node.log.iter().filter(|entry| entry.index <= node.commit_index) {
                let known = self.committed.entry(entry.index).or_insert_with(|| entry.clone());
                assert_eq!(known, entry, "committed index {} changed at {}", entry.index, node.node_id);
            }
        }
    }
}

/// Run one drawn step; `None` when it selects nothing or the kernel refuses it.
fn step(cohort: &mut Cohort, proposals: &mut u64, drawn: Step) -> Option<(String, ReplicaTransition)> {
    let members = cohort.members();
    let member = |target: usize| members[target.checked_rem(members.len()).unwrap_or_default()];
    let (node, event) = match drawn {
        Step::Timeout(target) => {
            let node = member(target);
            (node.to_owned(), ReplicaEvent::ElectionTimeout {
                timer_ref: cohort.node(node).active_election_timer_ref.clone(),
            })
        }
        Step::Heartbeat(target) => (member(target).to_owned(), ReplicaEvent::HeartbeatTimeout),
        Step::Propose(target) => {
            *proposals += 1;
            (member(target).to_owned(), ReplicaEvent::Propose {
                request_ref: test_ref(&format!("rebuild-property-request-{proposals}")),
                command_ref: test_ref(&format!("rebuild-property-command-{proposals}")),
                command_schema_ref: test_ref("rebuild-schema"),
            })
        }
        Step::Deliver(target) | Step::Duplicate(target) => {
            let position = target.checked_rem(cohort.in_flight.len())?;
            let envelope = if matches!(drawn, Step::Duplicate(_)) {
                cohort.in_flight.get(position).cloned()?
            } else {
                cohort.in_flight.remove(position)?
            };
            (envelope.to.clone(), ReplicaEvent::Message { envelope })
        }
        Step::Drop(target) => {
            let position = target.checked_rem(cohort.in_flight.len())?;
            cohort.in_flight.remove(position);
            return None;
        }
        Step::Settle => return None,
    };
    let transition = cohort.try_apply(&node, event).ok()?;
    assert!(!node.is_empty());
    assert_eq!(transition.next.node_id, node);
    Some((node, transition))
}

/// Run `schedule` from `cohort`, checking every step.
fn run_schedule(cohort: &mut Cohort, history: &mut History, schedule: &[Step]) {
    let mut proposals = 0;
    for drawn in schedule {
        let deliveries = match drawn {
            Step::Settle => vec![Step::Deliver(0); SETTLE_DELIVERIES],
            _ => vec![*drawn],
        };
        for delivery in deliveries {
            checked_step(cohort, history, &mut proposals, delivery);
        }
    }
}

fn sends(transition: &ReplicaTransition, wanted: impl Fn(&Message) -> bool) -> bool {
    transition
        .effects
        .iter()
        .any(|effect| matches!(effect, ReplicaEffect::Send { envelope } if wanted(&envelope.message)))
}

/// Each member's rebuild phase before a step: `None` for a voter, else its fence term if any.
fn rebuild_phases(cohort: &Cohort) -> std::collections::BTreeMap<String, Option<Option<u64>>> {
    let phase = |node: &str| cohort.is_rebuilding(node).then(|| cohort.fence_term(node));
    cohort.members().into_iter().map(|node| (node.to_owned(), phase(node))).collect()
}

fn checked_step(cohort: &mut Cohort, history: &mut History, proposals: &mut u64, drawn: Step) {
    let phases = rebuild_phases(cohort);
    let Some((node, transition)) = step(cohort, proposals, drawn) else {
        return;
    };
    history.observe(cohort);
    let Some(fence_before) = phases[&node] else {
        return;
    };
    assert_ne!(transition.next.role, ReplicaRole::Leader);
    assert!(!sends(&transition, |message| matches!(message, Message::VoteResponse { granted: true, .. })));
    assert!(!sends(&transition, |message| matches!(message, Message::RequestVote { .. })), "no election");
    let is_acknowledging = sends(&transition, |message| {
        matches!(
            message,
            Message::AppendResponse { success: true, .. }
                | Message::ReadAcknowledgement { .. }
                | Message::SnapshotResponse { accepted: true, .. }
        )
    });
    assert!(!(is_acknowledging && fence_before.is_none()), "no acknowledgement before the fence");
    if let (Some(fence), ReplicaRejoin::Voter) = (fence_before, &transition.next.rejoin) {
        assert!(crate::transition::is_rebuild_caught_up(&transition.next, fence), "admitted only once caught up");
    }
}

/// Deliver everything in flight, checking every delivery like a drawn one.
fn drain(cohort: &mut Cohort, history: &mut History) {
    let mut proposals = 0;
    for _ in 0..MAX_DRAIN_DELIVERIES {
        if cohort.in_flight.is_empty() {
            return;
        }
        checked_step(cohort, history, &mut proposals, Step::Deliver(0));
    }
    panic!("the cohort did not drain within {MAX_DRAIN_DELIVERIES} deliveries");
}

fn leader(cohort: &Cohort) -> Option<&'static str> {
    cohort.members().into_iter().find(|node| cohort.node(node).role == ReplicaRole::Leader)
}

/// A fair suffix: every rebuilding member retries, then voters campaign one at a time until one
/// wins, and the leader heartbeats. Some round must end with a leader and no rebuilding member.
fn converge(cohort: &mut Cohort, history: &mut History) {
    let mut proposals = 0;
    for _ in 0..CONVERGENCE_ROUNDS {
        drain(cohort, history);
        let (rebuilding, voters): (Vec<_>, Vec<_>) =
            cohort.members().into_iter().partition(|node| cohort.is_rebuilding(node));
        for node in rebuilding.into_iter().chain(voters) {
            if leader(cohort).is_some() && !cohort.is_rebuilding(node) {
                break;
            }
            checked_step(cohort, history, &mut proposals, Step::Timeout(index_of(cohort, node)));
            drain(cohort, history);
        }
        if let Some(leader) = leader(cohort) {
            for _ in 0..ROUND_HEARTBEATS {
                checked_step(cohort, history, &mut proposals, Step::Heartbeat(index_of(cohort, leader)));
                drain(cohort, history);
            }
        }
        if leader(cohort).is_some() && cohort.members().iter().all(|node| !cohort.is_rebuilding(node)) {
            assert!(leader(cohort).is_some());
            assert!(cohort.in_flight.is_empty());
            return;
        }
    }
    panic!("no leader with every member admitted after {CONVERGENCE_ROUNDS} fair rounds");
}

fn index_of(cohort: &Cohort, node: &str) -> usize {
    cohort.members().iter().position(|member| *member == node).expect("a member")
}

fn assert_rebuild_holds(voters: StaticVoterCount, schedule: &[Step]) {
    let (mut cohort, _lacking) = cohort_with_a_lost_acknowledgement(voters);
    let mut history = History::default();
    history.observe(&cohort);
    cohort.wipe(WIPED);
    run_schedule(&mut cohort, &mut history, schedule);
}

fn assert_empty_start_holds(voters: StaticVoterCount, schedule: &[Step]) {
    let mut cohort = Cohort::started_empty(voters);
    let mut history = History::default();
    run_schedule(&mut cohort, &mut history, schedule);
    converge(&mut cohort, &mut history);
}

// r[verify molten.consensus.disk_loss_rebuild]
#[hegel::test(test_cases = 64)]
fn hegel_three_voter_rebuilds_keep_election_and_commit_safety(tc: hegel::TestCase) {
    assert_rebuild_holds(StaticVoterCount::Three, &draw_schedule(&tc));
}

// r[verify molten.consensus.disk_loss_rebuild]
// r[verify molten.consensus.live_raft_static_voter_counts]
#[hegel::test(test_cases = 64)]
fn hegel_five_voter_rebuilds_keep_election_and_commit_safety(tc: hegel::TestCase) {
    assert_rebuild_holds(StaticVoterCount::Five, &draw_schedule(&tc));
}

// r[verify molten.consensus.disk_loss_rebuild_entry]
#[hegel::test(test_cases = 64)]
fn hegel_three_voter_empty_starts_stay_safe_and_elect(tc: hegel::TestCase) {
    assert_empty_start_holds(StaticVoterCount::Three, &draw_schedule(&tc));
}

// r[verify molten.consensus.disk_loss_rebuild_entry]
// r[verify molten.consensus.live_raft_static_voter_counts]
#[hegel::test(test_cases = 64)]
fn hegel_five_voter_empty_starts_stay_safe_and_elect(tc: hegel::TestCase) {
    assert_empty_start_holds(StaticVoterCount::Five, &draw_schedule(&tc));
}
