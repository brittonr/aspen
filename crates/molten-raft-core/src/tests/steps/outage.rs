//! A leader's quorum contact, in three- and five-voter groups: a leader no quorum acknowledged for
//! an election timeout refuses linearizable reads at once but still appends every proposal at its
//! next index (the consensus fast path has already given the command that position; the reliability
//! host refuses writes before proposing), a leader a quorum keeps acknowledging is unaffected, and
//! once the followers return a read completes within one heartbeat round, however many reads the
//! outage refused.

use super::*;

/// Reads attempted while the followers are down: more than the pending-read bound holds.
const OUTAGE_READS: usize = MAX_PENDING_REPLICA_READS + 72;
const MAX_DRAWN_ROUNDS: u64 = 12;

fn apply(state: &ReplicaState, event: ReplicaEvent) -> ReplicaTransition {
    apply_replica_event(state, event).expect("admitted transition")
}

fn propose(state: &ReplicaState, label: &str) -> ReplicaTransition {
    apply(state, ReplicaEvent::Propose {
        request_ref: test_ref(label),
        command_ref: test_ref(&format!("{label}-command")),
        command_schema_ref: test_ref("contact-schema"),
    })
}

fn read(state: &ReplicaState, label: &str) -> ReplicaTransition {
    apply(state, ReplicaEvent::Read {
        request_ref: test_ref(label),
        mode: ReadMode::Linearizable,
    })
}

fn window(state: &ReplicaState) -> u64 {
    crate::transition::acknowledgement_window(&state.profile)
}

fn is_cut_off(state: &ReplicaState) -> bool {
    crate::transition::is_cut_off_leader(state)
}

fn read_disposition(effects: &[ReplicaEffect], label: &str) -> Option<ReadDisposition> {
    let request_ref = test_ref(label);
    assert!(!label.is_empty());
    assert!(!request_ref.is_empty());
    effects.iter().find_map(|effect| match effect {
        ReplicaEffect::ReadOutcome {
            request_ref: outcome_ref,
            disposition,
            ..
        } if *outcome_ref == request_ref => Some(*disposition),
        ReplicaEffect::ReadOutcome { .. }
        | ReplicaEffect::PersistHardState { .. }
        | ReplicaEffect::PersistRebuildMarker { .. }
        | ReplicaEffect::PersistEntries { .. }
        | ReplicaEffect::FlushLog { .. }
        | ReplicaEffect::PersistCommit { .. }
        | ReplicaEffect::PersistSnapshot { .. }
        | ReplicaEffect::Send { .. }
        | ReplicaEffect::ArmElectionTimer { .. }
        | ReplicaEffect::ArmHeartbeatTimer
        | ReplicaEffect::RestoreApplicationSnapshot { .. }
        | ReplicaEffect::ApplyCommitted { .. }
        | ReplicaEffect::ProposalOutcome { .. }
        | ReplicaEffect::LifecycleChanged { .. } => None,
    })
}

fn is_appended(transition: &ReplicaTransition) -> bool {
    matches!(transition.effects.first(), Some(ReplicaEffect::PersistEntries { .. }))
}

/// The envelope a `Send` effect carries.
fn sent(effect: ReplicaEffect) -> Option<ReplicaMessageEnvelope> {
    let ReplicaEffect::Send { envelope } = effect else {
        return None;
    };
    Some(envelope)
}

/// Deliver every envelope `step` sends to a peer in `answering` and every answer back to node A.
/// Returns node A after the answers and the effects they planned.
fn exchange(
    step: &ReplicaTransition,
    followers: &mut [ReplicaState],
    answering: &[&str],
) -> (ReplicaState, Vec<ReplicaEffect>) {
    let answers = step
        .effects
        .iter()
        .cloned()
        .filter_map(sent)
        .filter(|envelope| answering.contains(&envelope.to.as_str()))
        .flat_map(|envelope| {
            let follower =
                followers.iter_mut().find(|follower| follower.node_id == envelope.to).expect("answering peer");
            let answered = apply(follower, ReplicaEvent::Message { envelope });
            *follower = answered.next;
            answered.effects.into_iter().filter_map(sent)
        })
        .collect::<Vec<_>>();
    let mut leader = step.next.clone();
    assert!(!leader.node_id.is_empty());
    assert!(answering.len() <= followers.len());
    let planned = answers
        .into_iter()
        .flat_map(|envelope| {
            let received = apply(&leader, ReplicaEvent::Message { envelope });
            leader = received.next;
            received.effects
        })
        .collect();
    (leader, planned)
}

/// One heartbeat of node A whose envelopes reach only the peers in `answering`.
fn round(
    leader: &ReplicaState,
    followers: &mut [ReplicaState],
    answering: &[&str],
) -> (ReplicaState, Vec<ReplicaEffect>) {
    exchange(&apply(leader, ReplicaEvent::HeartbeatTimeout), followers, answering)
}

/// Node A leads `voters` and commits its no-op through every peer, so its reads would start; then
/// every peer falls silent. Returns node A after one election timeout of silent heartbeats, and
/// after one heartbeat more.
fn silent_leader(voters: StaticVoterCount) -> (ReplicaState, ReplicaState) {
    let (leader, mut followers) = super::voters::elected(voters);
    let (mut state, _committed) = round(&leader, &mut followers, super::voters::peers(voters));
    for _ in 0..window(&state) {
        state = apply(&state, ReplicaEvent::HeartbeatTimeout).next;
    }
    let silent = apply(&state, ReplicaEvent::HeartbeatTimeout).next;
    (state, silent)
}

// r[verify molten.consensus.raft_leader_quorum_contact]
#[test]
fn a_leader_no_quorum_acknowledged_for_an_election_timeout_refuses_reads() {
    for voters in StaticVoterCount::ALL {
        let (within, silent) = silent_leader(voters);
        assert!(window(&within) * within.profile.heartbeat_ticks >= within.profile.election_min_ticks);
        assert!(!is_cut_off(&within), "{voters:?}: the last answers count for a whole election timeout");
        let started = read(&within, "within-the-window");
        assert_eq!(read_disposition(&started.effects, "within-the-window"), None, "{voters:?}: the read starts");
        assert!(started.next.pending_reads.contains_key(&test_ref("within-the-window")), "{voters:?}");

        assert!(is_cut_off(&silent), "{voters:?}: one heartbeat more and no quorum acknowledged");
        assert_eq!((silent.role, silent.current_term), (ReplicaRole::Leader, within.current_term));
        let refused = read(&silent, "without-quorum-read");
        assert_eq!(refused.effects, [ReplicaEffect::ReadOutcome {
            request_ref: test_ref("without-quorum-read"),
            mode: ReadMode::Linearizable,
            disposition: ReadDisposition::Retryable,
            observed_index: silent.last_applied,
        }]);
        assert_eq!(refused.next, silent, "{voters:?}: a refused read is not pending and probes nobody");
    }
}

// r[verify molten.consensus.raft_leader_quorum_contact]
#[test]
fn a_cut_off_leader_still_appends_a_proposal_at_its_next_index() {
    for voters in StaticVoterCount::ALL {
        let (_within, silent) = silent_leader(voters);
        assert!(is_cut_off(&silent), "{voters:?}");
        let next_index = silent.log.last().map_or(INITIAL_LOG_INDEX, |entry| entry.index + NEXT_LOG_INDEX_STEP);
        let appended = propose(&silent, "cut-off-write");
        let Some(ReplicaEffect::PersistEntries { entries, .. }) = appended.effects.first() else {
            panic!("{voters:?}: a cut-off leader appends: {:?}", appended.effects);
        };
        assert_eq!(entries.iter().map(|entry| entry.index).collect::<Vec<_>>(), [next_index], "{voters:?}");
        assert_eq!(appended.next.log.last().map(|entry| entry.request_ref.clone()), Some(test_ref("cut-off-write")));
    }
}

// r[verify molten.consensus.raft_leader_quorum_contact]
#[test]
fn a_leader_a_quorum_keeps_acknowledging_serves_through_many_election_timeouts() {
    for voters in StaticVoterCount::ALL {
        let (mut state, mut followers) = super::voters::elected(voters);
        // Just enough peers for a quorum answer; the others stay silent throughout.
        let answering = &super::voters::peers(voters)[..voters.quorum_total() - 1];
        for _ in 0..window(&state) * 3 {
            state = round(&state, &mut followers, answering).0;
            assert!(!is_cut_off(&state), "{voters:?}");
        }
        assert!(is_appended(&propose(&state, "with-quorum-write")), "{voters:?}");
        let started = read(&state, "with-quorum-read");
        assert_eq!(read_disposition(&started.effects, "with-quorum-read"), None, "{voters:?}");
        let (_leader, served) = exchange(&started, &mut followers, answering);
        assert_eq!(read_disposition(&served, "with-quorum-read"), Some(ReadDisposition::Current), "{voters:?}");
    }
}

// r[verify molten.consensus.raft_leader_quorum_contact]
#[test]
fn once_the_followers_return_a_read_completes_within_one_heartbeat_round_after_many_refused_reads() {
    let (leader, mut followers) = super::voters::elected(StaticVoterCount::Three);
    let peers = [NODE_B, NODE_C];
    let (mut state, _committed) = round(&leader, &mut followers, &peers);
    state = read(&state, "read-before-the-outage").next;
    for _ in 0..=window(&state) {
        state = apply(&state, ReplicaEvent::HeartbeatTimeout).next;
    }
    assert!(is_cut_off(&state));
    for attempt in 0..OUTAGE_READS {
        let label = format!("outage-read-{attempt}");
        let refused = read(&state, &label);
        assert_eq!(read_disposition(&refused.effects, &label), Some(ReadDisposition::Retryable), "{label}");
        state = refused.next;
    }
    assert_eq!(state.pending_reads.len(), 1, "only the read from before the outage is pending");

    // The followers return: the next heartbeat's appends and re-probe restore contact and complete
    // the earlier read, and a new read completes on its first probes.
    let (state, returned) = round(&state, &mut followers, &peers);
    assert!(!is_cut_off(&state));
    assert_eq!(read_disposition(&returned, "read-before-the-outage"), Some(ReadDisposition::Current));
    let (state, served) = exchange(&read(&state, "read-after-the-return"), &mut followers, &peers);
    assert_eq!(read_disposition(&served, "read-after-the-return"), Some(ReadDisposition::Current));
    assert!(state.pending_reads.is_empty());
}

// r[verify molten.consensus.raft_leader_quorum_contact]
#[hegel::test(test_cases = 64)]
fn hegel_a_leader_is_cut_off_exactly_when_no_quorum_answered_within_the_window(tc: hegel::TestCase) {
    let voters = StaticVoterCount::ALL[tc.draw(hegel::generators::integers::<usize>().min_value(0).max_value(1))];
    let peers = super::voters::peers(voters);
    let (leader, mut followers) = super::voters::elected(voters);
    // Every peer answers the first heartbeat, which commits the no-op so reads can start.
    let (mut state, _committed) = round(&leader, &mut followers, peers);
    let window = window(&state);
    // Each peer's latest answer, in heartbeats.
    let mut answered = vec![1_u64; peers.len()];
    let rounds = tc.draw(hegel::generators::integers::<u64>().min_value(1).max_value(MAX_DRAWN_ROUNDS));
    for heartbeat in 2..=rounds + 1 {
        let mask = tc.draw(hegel::generators::integers::<u32>().min_value(0).max_value((1 << peers.len()) - 1));
        let answering = peers.iter().enumerate().filter(|(bit, _)| mask & (1 << bit) != 0).map(|(_, peer)| *peer);
        let answering = answering.collect::<Vec<_>>();
        for (slot, peer) in answered.iter_mut().zip(peers) {
            if answering.contains(peer) {
                *slot = heartbeat;
            }
        }
        state = round(&state, &mut followers, &answering).0;
        let recent = answered.iter().filter(|at| heartbeat - **at <= window).count();
        let is_expected_cut_off = recent + 1 < voters.quorum_total();
        assert_eq!(is_cut_off(&state), is_expected_cut_off, "{voters:?} at heartbeat {heartbeat}: {answered:?}");
        let refused = read_disposition(&read(&state, "drawn-read").effects, "drawn-read");
        assert_eq!(refused == Some(ReadDisposition::Retryable), is_expected_cut_off);
        assert!(is_appended(&propose(&state, "drawn-write")), "a proposal is always appended");
    }
}
