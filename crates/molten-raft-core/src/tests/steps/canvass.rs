//! Pre-vote and leader stickiness (Raft dissertation §9.6) in three- and five-voter groups: a
//! timeout raises no term, a voter that hears a current leader refuses, only a quorum of grants
//! starts the real election, and a response to an earlier round counts for nothing.

mod rounds;
mod terms;

use super::*;

const NODES: [&str; MAX_STATIC_VOTER_COUNT] = [NODE_A, NODE_B, NODE_C, NODE_D, NODE_E];

fn apply(state: &ReplicaState, event: ReplicaEvent) -> ReplicaTransition {
    apply_replica_event(state, event).expect("admitted transition")
}

fn deliver(state: &ReplicaState, envelope: ReplicaMessageEnvelope) -> ReplicaTransition {
    apply(state, ReplicaEvent::Message { envelope })
}

/// Node A leads `voters` after a pre-vote round and an election, and one heartbeat round reached
/// every follower, so each follower holds fresh leader contact. Returns the leader and the
/// followers, node B first.
fn led(voters: StaticVoterCount) -> (ReplicaState, Vec<ReplicaState>) {
    let peers: Vec<ReplicaState> = NODES[1..voters.voter_total()].iter().map(|peer| voter_in(peer, voters)).collect();
    let granters: Vec<&ReplicaState> = peers[..voters.quorum_total() - 1].iter().collect();
    let election = campaign(&voter_in(NODE_A, voters), &granters);
    let mut leader = election.next.clone();
    let mut voted = Vec::with_capacity(peers.len());
    for peer in &peers {
        let vote = deliver(peer, sent_envelope_to(&election, &peer.node_id));
        leader = deliver(&leader, sent_envelope_to(&vote, NODE_A)).next;
        voted.push(vote.next);
    }
    assert_eq!(leader.role, ReplicaRole::Leader);
    let heartbeat = apply(&leader, ReplicaEvent::HeartbeatTimeout);
    let mut leader = heartbeat.next.clone();
    let mut followers = Vec::with_capacity(voted.len());
    for follower in &voted {
        let appended = deliver(follower, sent_envelope_to(&heartbeat, &follower.node_id));
        assert!(appended.next.is_leader_contact_fresh, "{} heard its leader", follower.node_id);
        leader = deliver(&leader, sent_envelope_to(&appended, NODE_A)).next;
        followers.push(appended.next);
    }
    (leader, followers)
}

/// `voter`'s answer to the pre-vote `round` sent it; answering never changes the voter's state.
fn answer(voter: &ReplicaState, round: &ReplicaTransition) -> (bool, ReplicaMessageEnvelope) {
    let answered = deliver(voter, sent_envelope_to(round, &voter.node_id));
    assert_eq!(&answered.next, voter, "{} changed state answering a pre-vote", voter.node_id);
    let response = sent_envelope_to(&answered, &round.next.node_id);
    let Message::PreVoteResponse { granted, .. } = response.message else {
        panic!("expected a pre-vote response, got {:?}", response.message);
    };
    (granted, response)
}

fn is_granted(voter: &ReplicaState, round: &ReplicaTransition) -> bool {
    answer(voter, round).0
}

/// Whether any effect persists anything.
fn persists(transition: &ReplicaTransition) -> bool {
    transition.effects.iter().any(|effect| {
        matches!(
            effect,
            ReplicaEffect::PersistHardState { .. }
                | ReplicaEffect::PersistEntries { .. }
                | ReplicaEffect::PersistCommit { .. }
                | ReplicaEffect::PersistSnapshot { .. }
        )
    })
}

fn assert_refused_while_fresh_and_granted_after_the_timeout(voters: StaticVoterCount) {
    let (leader, followers) = led(voters);
    let (challenger, others) = followers.split_first().expect("node B");
    let round = time_out(challenger);
    assert!(round.next.pre_vote.is_some(), "{voters:?}: node B opens a pre-vote round");
    assert!(!persists(&round), "{voters:?}: a timeout persists nothing: {:?}", round.effects);
    assert_eq!(round.next.current_term, challenger.current_term);
    assert!(!is_granted(&leader, &round), "{voters:?}: a leader with quorum contact refuses");
    for voter in others {
        assert!(!is_granted(voter, &round), "{voters:?}: {} hears its leader", voter.node_id);
    }
    let voter = &others[0];
    let own_timeout = time_out(voter);
    assert!(!own_timeout.next.is_leader_contact_fresh);
    assert!(is_granted(&own_timeout.next, &round), "{voters:?}: a voter whose own timer fired grants");
    let lapsed = apply(voter, ReplicaEvent::LeaderContactLapsed);
    assert!(lapsed.effects.is_empty(), "{voters:?}: a lapse plans nothing");
    assert!(!lapsed.next.is_leader_contact_fresh);
    assert_eq!(lapsed.next.current_term, voter.current_term);
    assert!(is_granted(&lapsed.next, &round), "{voters:?}: a voter whose leader contact lapsed grants");
}

// r[verify molten.consensus.raft_leader_stickiness]
#[test]
fn a_pre_vote_is_refused_while_the_leader_is_fresh_and_granted_after_the_election_timeout() {
    for voters in StaticVoterCount::ALL {
        assert_refused_while_fresh_and_granted_after_the_timeout(voters);
    }
}

// r[verify molten.consensus.raft_leader_stickiness]
#[test]
fn a_leader_cut_off_from_a_quorum_judges_a_pre_vote_on_the_log_alone() {
    for voters in StaticVoterCount::ALL {
        let (mut leader, followers) = led(voters);
        let round = time_out(&followers[0]);
        assert!(!is_granted(&leader, &round), "{voters:?}: a leader with quorum contact refuses");
        for _ in 0..=crate::transition::acknowledgement_window(&leader.profile) {
            leader = apply(&leader, ReplicaEvent::HeartbeatTimeout).next;
        }
        assert!(crate::transition::is_cut_off_leader(&leader), "{voters:?}");
        assert!(is_granted(&leader, &round), "{voters:?}: a cut-off leader grants an up-to-date pre-vote");
        assert_eq!(leader.role, ReplicaRole::Leader, "{voters:?}: granting keeps the leader's role");
    }
}

// r[verify molten.consensus.raft_pre_vote]
#[test]
fn a_pre_vote_from_a_less_up_to_date_log_is_refused_without_a_leader() {
    for voters in StaticVoterCount::ALL {
        let (leader, followers) = led(voters);
        let proposal = apply(&leader, ReplicaEvent::Propose {
            request_ref: test_ref("pre-vote-log-check-request"),
            command_ref: test_ref("pre-vote-log-check-command"),
            command_schema_ref: test_ref("pre-vote-log-check-schema"),
        });
        let ahead = deliver(&followers[1], sent_envelope_to(&proposal, &followers[1].node_id)).next;
        let lapsed = apply(&ahead, ReplicaEvent::LeaderContactLapsed).next;
        let round = time_out(&followers[0]);
        assert!(!is_granted(&lapsed, &round), "{voters:?}: a lagging pre-candidate is refused");
    }
}

// r[verify molten.consensus.raft_pre_vote]
#[test]
fn a_recovering_participant_refuses_every_pre_vote() {
    let mut recovering = started_state(NODE_C);
    recovering.rejoin = ReplicaRejoin::Recovering(RecoveryRound {
        round_ref: recovering.active_election_timer_ref.clone(),
        fence_term: None,
        peers: std::collections::BTreeMap::new(),
    });
    let round = time_out(&started_state(NODE_A));
    assert!(!is_granted(&recovering, &round));
}
