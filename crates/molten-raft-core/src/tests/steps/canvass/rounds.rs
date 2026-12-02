//! Pre-vote rounds: a failed round persists nothing, a quorum of grants starts the real election,
//! and a response to an earlier or closed round is ignored.

use super::*;

/// Node B's round in a group whose other followers' leader contact lapsed, and their answers.
fn lapsed_round(voters: StaticVoterCount) -> (ReplicaTransition, Vec<ReplicaMessageEnvelope>) {
    let (_leader, followers) = led(voters);
    let (challenger, others) = followers.split_first().expect("node B");
    let round = time_out(challenger);
    let grants = others
        .iter()
        .map(|voter| {
            let lapsed = apply(voter, ReplicaEvent::LeaderContactLapsed).next;
            let (granted, response) = answer(&lapsed, &round);
            assert!(granted, "{voters:?}: {} grants after its lapse", voter.node_id);
            response
        })
        .collect();
    (round, grants)
}

// r[verify molten.consensus.raft_pre_vote]
#[test]
fn a_failed_pre_vote_round_leaves_term_and_vote_unchanged() {
    for voters in StaticVoterCount::ALL {
        let (leader, followers) = led(voters);
        let (challenger, others) = followers.split_first().expect("node B");
        let round = time_out(challenger);
        let mut state = round.next.clone();
        for voter in std::iter::once(&leader).chain(others) {
            let (granted, response) = answer(voter, &round);
            assert!(!granted, "{voters:?}: {} refuses", voter.node_id);
            let step = deliver(&state, response);
            assert!(step.effects.is_empty(), "{voters:?}: a refusal plans nothing: {:?}", step.effects);
            state = step.next;
        }
        assert_eq!(state.current_term, challenger.current_term, "{voters:?}");
        assert_eq!(state.voted_for, challenger.voted_for, "{voters:?}");
        assert_eq!(state.role, ReplicaRole::Follower, "{voters:?}");
        let again = time_out(&state);
        assert!(!persists(&again), "{voters:?}: the next round persists nothing either");
        assert_eq!(again.next.current_term, challenger.current_term, "{voters:?}");
    }
}

// r[verify molten.consensus.raft_pre_vote]
#[test]
fn a_quorum_of_pre_votes_starts_the_real_election() {
    for voters in StaticVoterCount::ALL {
        let (round, grants) = lapsed_round(voters);
        let term = round.next.current_term;
        let needed = voters.quorum_total() - 1;
        let mut state = round.next.clone();
        for response in &grants[..needed - 1] {
            let step = deliver(&state, response.clone());
            assert!(step.effects.is_empty(), "{voters:?}: a grant short of a quorum plans nothing");
            assert_eq!(step.next.current_term, term, "{voters:?}");
            state = step.next;
        }
        let election = deliver(&state, grants[needed - 1].clone());
        assert_eq!(election.next.role, ReplicaRole::Candidate, "{voters:?}");
        assert_eq!(election.next.current_term, term + NEXT_TERM_STEP, "{voters:?}");
        assert_eq!(election.next.voted_for.as_deref(), Some(NODE_B), "{voters:?}");
        assert_eq!(election.next.pre_vote, None, "{voters:?}");
        assert!(
            matches!(election.effects.first(), Some(ReplicaEffect::PersistHardState {
            term: persisted, voted_for: Some(vote), ..
        }) if *persisted == term + NEXT_TERM_STEP && vote == NODE_B),
            "{voters:?}: {:?}",
            election.effects
        );
        let requests = election
            .effects
            .iter()
            .filter(|effect| {
                matches!(effect, ReplicaEffect::Send { envelope } if matches!(envelope.message,
                Message::RequestVote { term: requested, .. } if requested == term + NEXT_TERM_STEP))
            })
            .count();
        assert_eq!(requests, voters.voter_total() - 1, "{voters:?}: a vote request to every peer");
        for late in &grants[needed..] {
            let ignored = deliver(&election.next, late.clone());
            assert_eq!(ignored.next, election.next, "{voters:?}: a grant after the election starts is stale");
            assert!(ignored.effects.is_empty(), "{voters:?}");
        }
    }
}

// r[verify molten.consensus.raft_pre_vote]
#[test]
fn stale_pre_vote_responses_are_ignored() {
    for voters in StaticVoterCount::ALL {
        let (round, grants) = lapsed_round(voters);
        let grant = grants[0].clone();

        let later = time_out(&round.next);
        let earlier_round = deliver(&later.next, grant.clone());
        assert_eq!(earlier_round.next, later.next, "{voters:?}: a grant for the earlier round is ignored");
        assert!(earlier_round.effects.is_empty(), "{voters:?}");

        let mut other_term = grant.clone();
        if let Message::PreVoteResponse { term, .. } = &mut other_term.message {
            *term += NEXT_TERM_STEP;
        }
        let mismatched = deliver(&round.next, other_term);
        assert_eq!(mismatched.next, round.next, "{voters:?}: a grant for another term is ignored");

        let (leader, _followers) = led(voters);
        let heartbeat = apply(&leader, ReplicaEvent::HeartbeatTimeout);
        let contacted = deliver(&round.next, sent_envelope_to(&heartbeat, NODE_B)).next;
        assert_eq!(contacted.pre_vote, None, "{voters:?}: leader contact closes the round");
        let closed = deliver(&contacted, grant);
        assert_eq!(closed.next, contacted, "{voters:?}: a grant after the round closed is ignored");
        assert!(closed.effects.is_empty(), "{voters:?}");
    }
}
