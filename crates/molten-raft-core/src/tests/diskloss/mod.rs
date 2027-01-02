//! The rebuild of a member that lost its durable Raft state, in three- and five-voter groups.

mod detection;
mod fresh;
mod harness;
mod prevote;
mod property;

/// The deterministic cohort every disk-loss test drives.
type Cohort = harness::Cohort;

use super::*;

const LEADER: &str = NODE_A;
const WIPED: &str = NODE_C;
const LOST_ACK_LABEL: &str = "lost-ack";

/// A cohort whose leader committed `lost-ack` at [`FIRST_PROPOSAL_INDEX`] with the acknowledgement
/// of [`WIPED`] completing the quorum. The members outside that quorum were stopped then and lack
/// it; they run again. Returns them, in membership order.
fn cohort_with_a_lost_acknowledgement(voters: StaticVoterCount) -> (Cohort, Vec<&'static str>) {
    let mut cohort = Cohort::started(voters);
    cohort.timeout(LEADER);
    cohort.settle();
    assert_eq!(cohort.node(LEADER).role, ReplicaRole::Leader);
    cohort.heartbeat(LEADER);
    cohort.settle();
    let others = cohort.members().into_iter().filter(|node| *node != LEADER && *node != WIPED);
    let holders = [LEADER, WIPED].into_iter().chain(others).take(voters.quorum_total()).collect::<Vec<_>>();
    let lacking = cohort.members().into_iter().filter(|node| !holders.contains(node)).collect::<Vec<_>>();
    cohort.stopped.extend(lacking.iter().map(|node| (*node).to_owned()));
    cohort.propose(LEADER, harness::ProposalLabel(LOST_ACK_LABEL));
    cohort.settle();
    assert_eq!(cohort.node(LEADER).commit_index, FIRST_PROPOSAL_INDEX, "the wiped member's ack commits it");
    cohort.stopped.clear();
    (cohort, lacking)
}

fn lost_ack_entry(state: &ReplicaState) -> Option<&ReplicatedEntry> {
    state.log.iter().find(|entry| entry.index == FIRST_PROPOSAL_INDEX)
}

fn planned_hard_state(cohort: &Cohort, node: &str, term: u64) -> bool {
    cohort.planned[node].iter().any(|effect| {
        matches!(effect, ReplicaEffect::PersistHardState { term: persisted, voted_for: None, .. } if *persisted == term)
    })
}

/// The whole rebuild: no fence without every peer's report, a fence above the floor that ends the
/// floor term, no vote until a leader elected without the member covers its log with a fence-term
/// commit, and then an ordinary voter holding the entry its lost acknowledgement committed.
fn rebuild_scenario(voters: StaticVoterCount) {
    let (mut cohort, lacking) = cohort_with_a_lost_acknowledgement(voters);
    let floor = cohort.node(LEADER).current_term;
    cohort.wipe(WIPED);
    let straggler = lacking[0];

    cohort.stopped.insert(straggler.to_owned());
    cohort.timeout(WIPED);
    cohort.settle();
    assert_eq!(cohort.fence_term(WIPED), None, "one report missing keeps the floor phase");
    cohort.stopped.clear();
    let retry = cohort.timeout(WIPED);
    let queried = retry.effects.iter().filter_map(|effect| match effect {
        ReplicaEffect::Send { envelope } => Some(envelope.to.as_str()),
        ReplicaEffect::PersistHardState { .. }
        | ReplicaEffect::PersistRebuildMarker { .. }
        | ReplicaEffect::PersistEntries { .. }
        | ReplicaEffect::FlushLog { .. }
        | ReplicaEffect::PersistCommit { .. }
        | ReplicaEffect::PersistSnapshot { .. }
        | ReplicaEffect::ArmElectionTimer { .. }
        | ReplicaEffect::ArmHeartbeatTimer
        | ReplicaEffect::RestoreApplicationSnapshot { .. }
        | ReplicaEffect::ApplyCommitted { .. }
        | ReplicaEffect::ProposalOutcome { .. }
        | ReplicaEffect::ReadOutcome { .. }
        | ReplicaEffect::LifecycleChanged { .. } => None,
    });
    assert_eq!(queried.collect::<Vec<_>>(), vec![straggler], "only the unreported peer is queried again");
    cohort.settle();
    let fence = cohort.fence_term(WIPED).expect("every peer reported");
    assert_eq!(fence, floor + NEXT_TERM_STEP);
    assert!(planned_hard_state(&cohort, WIPED, fence), "the fence term is durable with no vote");
    assert!(cohort.nodes.values().all(|node| node.current_term >= fence && node.role != ReplicaRole::Leader));

    cohort.timeout(straggler);
    cohort.settle();
    assert_ne!(cohort.node(straggler).role, ReplicaRole::Leader, "a member lacking a committed entry loses");
    cohort.timeout(LEADER);
    cohort.settle();
    assert_eq!(cohort.node(LEADER).role, ReplicaRole::Leader);
    assert!(cohort.is_rebuilding(WIPED), "a commit below the fence term admits nothing");
    cohort.heartbeat(LEADER);
    cohort.settle();
    assert!(!cohort.is_rebuilding(WIPED), "a fence-term commit admits the member");
    assert!(!cohort.granted_a_vote(WIPED), "no vote before admission");
    assert_eq!(lost_ack_entry(cohort.node(WIPED)), lost_ack_entry(cohort.node(LEADER)));
    assert!(lost_ack_entry(cohort.node(WIPED)).is_some());
    let is_cleared = cohort.planned[WIPED].contains(&ReplicaEffect::PersistRebuildMarker { rebuild: None });
    assert!(is_cleared, "admission clears the durable marker");

    // Pre-vote's leader stickiness holds the group to a live leader, so the next election follows
    // the leader's loss.
    cohort.lose_leader(LEADER);
    cohort.timeout(straggler);
    cohort.settle();
    assert!(cohort.granted_a_vote(WIPED), "an admitted member votes again");
    assert_eq!(cohort.node(straggler).role, ReplicaRole::Leader);
}

// r[verify molten.consensus.disk_loss_rebuild]
#[test]
fn three_voters_rebuild_a_wiped_member_that_votes_only_after_catching_up() {
    rebuild_scenario(StaticVoterCount::Three);
}

// r[verify molten.consensus.disk_loss_rebuild]
// r[verify molten.consensus.live_raft_static_voter_counts]
#[test]
fn five_voters_rebuild_a_wiped_member_that_votes_only_after_catching_up() {
    rebuild_scenario(StaticVoterCount::Five);
}

// r[verify molten.consensus.disk_loss_rebuild]
#[test]
fn a_member_before_its_fence_refuses_votes_acknowledges_nothing_and_reports_only_its_term() {
    for voters in StaticVoterCount::ALL {
        let (mut cohort, lacking) = cohort_with_a_lost_acknowledgement(voters);
        cohort.wipe(WIPED);
        cohort.heartbeat(LEADER);
        cohort.settle();
        cohort.timeout(lacking[0]);
        cohort.settle();
        cohort.stopped.insert(lacking[0].to_owned());
        let query = peer_query(cohort.node(LEADER), WIPED, INITIAL_LOG_INDEX);
        let answered = cohort.apply(WIPED, query);
        assert!(answered.effects.is_empty(), "{voters:?}: a partial log is no storage-fault evidence");
        let query = peer_query(cohort.node(LEADER), WIPED, TERM_ONLY_FROM_INDEX);
        let answered = cohort.apply(WIPED, query);
        let [ReplicaEffect::Send { envelope }] = answered.effects.as_slice() else {
            panic!("{voters:?}: a rebuild's term-only query is answered: {:?}", answered.effects);
        };
        let Message::RecoveryReport {
            term,
            last_log_index,
            entries,
            ..
        } = &envelope.message
        else {
            panic!("{voters:?}: the answer is a report: {envelope:?}");
        };
        let wiped = cohort.node(WIPED);
        let last = wiped.log.last().map_or(INITIAL_COMMIT_INDEX, |entry| entry.index);
        assert_eq!((*term, *last_log_index), (wiped.current_term, last), "{voters:?}: a truthful report");
        assert!(entries.is_empty(), "{voters:?}: a term-only report carries no entries");
        let queries = cohort.timeout(WIPED);
        assert!(
            queries.effects.iter().all(|effect| matches!(
                effect,
                ReplicaEffect::ArmElectionTimer { .. }
                    | ReplicaEffect::Send {
                        envelope: ReplicaMessageEnvelope {
                            message: Message::RecoveryQuery { .. },
                            ..
                        }
                    }
            )),
            "{voters:?}: a timeout before the fence only queries: {:?}",
            queries.effects
        );
        cohort.settle();
        assert_eq!(cohort.fence_term(WIPED), None, "{voters:?}: one peer is still unreported");
        let is_refused = cohort.planned[WIPED].iter().any(|effect| {
            matches!(effect, ReplicaEffect::Send {
                envelope: ReplicaMessageEnvelope {
                    message: Message::VoteResponse { granted: false, .. }
                        | Message::PreVoteResponse { granted: false, .. },
                    ..
                }
            })
        });
        assert!(is_refused, "{voters:?}: the candidate's (pre-)vote request is answered with a refusal");
        assert!(!cohort.granted_a_vote(WIPED), "{voters:?}: no vote before the fence");
        assert!(!cohort.granted_a_pre_vote(WIPED), "{voters:?}: and no pre-vote");
        assert!(!cohort.acknowledged(WIPED), "{voters:?}: no acknowledgement before the fence");
    }
}

/// The `from_index` of a rebuild's floor query: no entry has it, so a report carries none.
const TERM_ONLY_FROM_INDEX: u64 = u64::MAX;

/// A recovery query from `peer` to `to` from `from_index`: [`INITIAL_LOG_INDEX`] as a storage-fault
/// recovery sends it, [`TERM_ONLY_FROM_INDEX`] as a rebuild's floor does.
fn peer_query(peer: &ReplicaState, to: &str, from_index: u64) -> ReplicaEvent {
    ReplicaEvent::Message {
        envelope: ReplicaMessageEnvelope {
            group_binding_ref: peer.profile.group_binding_ref.clone(),
            service_generation: peer.profile.service_generation,
            from: peer.node_id.clone(),
            to: to.to_owned(),
            message: Message::RecoveryQuery {
                term: peer.current_term,
                requester_id: peer.node_id.clone(),
                round_ref: test_ref("peer-round"),
                from_index,
                is_barrier: false,
                config_epoch: peer.membership.config_epoch,
                fencing_epoch: peer.profile.fencing_epoch,
            },
        },
    }
}

// r[verify molten.consensus.disk_loss_rebuild]
#[test]
fn only_a_commit_of_a_term_at_or_above_the_fence_admits() {
    let state = committed_leader();
    let term = state.current_term;
    assert!(crate::transition::is_rebuild_caught_up(&state, term), "a commit of the fence term covers the log");
    assert!(!crate::transition::is_rebuild_caught_up(&state, term + NEXT_TERM_STEP), "an older commit does not");
}

// r[verify molten.consensus.disk_loss_rebuild_entry]
#[test]
fn a_rebuild_resumed_after_a_restart_keeps_its_durable_term_and_log_and_fences_above_them() {
    for voters in StaticVoterCount::ALL {
        let (mut cohort, _lacking) = cohort_with_a_lost_acknowledgement(voters);
        let survivor = cohort.node(WIPED).clone();
        let resumed =
            crate::transition::begin_rebuild(&survivor, RebuildCause::EmptyStart, test_ref("resumed"), &TestIdentity)
                .expect("a durable state resumes its rebuild");
        assert_eq!((resumed.current_term, &resumed.log), (survivor.current_term, &survivor.log));
        assert_eq!(resumed.role, ReplicaRole::Follower);
        cohort.nodes.insert(WIPED.to_owned(), resumed);
        cohort.timeout(WIPED);
        cohort.settle();
        assert_eq!(cohort.fence_term(WIPED), Some(survivor.current_term + NEXT_TERM_STEP));
        let invalid =
            crate::transition::begin_rebuild(&survivor, RebuildCause::EmptyStart, "round".into(), &TestIdentity);
        assert!(invalid.is_err(), "a rebuild round must be a content ref");
    }
}
