//! A pre-vote asks whether the voter could still vote for the pre-candidate in the round's term,
//! judged as a vote request would be: never in a term below the voter's own, and in the voter's own
//! term only while its vote there is free or already the pre-candidate's.

use super::*;

/// Node A's pre-vote round in a `voters` group and the term it asks about.
fn round_of_a(voters: StaticVoterCount) -> (ReplicaTransition, u64) {
    let round = time_out(&voter_in(NODE_A, voters));
    let term = round.next.pre_vote.as_ref().expect("node A opens a pre-vote round").term;
    (round, term)
}

/// Node C of a `voters` group at `term`, having voted for `voted_for` there.
fn voter_at(voters: StaticVoterCount, term: u64, voted_for: Option<&str>) -> ReplicaState {
    let mut voter = voter_in(NODE_C, voters);
    voter.current_term = term;
    voter.voted_for = voted_for.map(str::to_string);
    voter.active_election_timer_ref = election_timer_ref(&voter);
    voter
}

// r[verify molten.consensus.raft_pre_vote]
#[test]
fn a_pre_vote_for_a_term_below_the_voters_own_is_refused() {
    for voters in StaticVoterCount::ALL {
        let (round, term) = round_of_a(voters);
        let ahead = voter_at(voters, term + NEXT_TERM_STEP, None);
        assert!(!is_granted(&ahead, &round), "{voters:?}: a voter past the round's term refuses");
    }
}

// r[verify molten.consensus.raft_pre_vote]
#[test]
fn a_pre_vote_in_the_voters_term_is_refused_after_a_vote_for_another_candidate() {
    for voters in StaticVoterCount::ALL {
        let (round, term) = round_of_a(voters);
        let voted = voter_at(voters, term, Some(NODE_B));
        assert!(!is_granted(&voted, &round), "{voters:?}: a voter bound to node B refuses node A");
    }
}

// r[verify molten.consensus.raft_pre_vote]
#[test]
fn a_real_vote_for_another_candidate_binds_the_voters_pre_vote_in_that_term() {
    let election = campaign(&started_state(NODE_B), &[&started_state(NODE_C)]);
    let voted = deliver(&started_state(NODE_C), sent_envelope_to(&election, NODE_C)).next;
    assert_eq!(voted.voted_for.as_deref(), Some(NODE_B));
    let (round, term) = round_of_a(StaticVoterCount::Three);
    assert_eq!(voted.current_term, term, "node C voted in the term node A's round asks about");
    assert!(!is_granted(&voted, &round), "node C's vote for node B refuses node A");
}

// r[verify molten.consensus.raft_pre_vote]
#[test]
fn a_pre_vote_in_the_voters_term_is_granted_while_its_vote_is_free_or_already_the_pre_candidates() {
    for voters in StaticVoterCount::ALL {
        let (round, term) = round_of_a(voters);
        for voted_for in [None, Some(NODE_A)] {
            let voter = voter_at(voters, term, voted_for);
            assert!(is_granted(&voter, &round), "{voters:?}: a voter that voted for {voted_for:?} grants");
        }
    }
}

// r[verify molten.consensus.raft_pre_vote]
#[test]
fn a_pre_vote_for_a_term_above_the_voters_is_granted_whatever_its_earlier_vote() {
    for voters in StaticVoterCount::ALL {
        let (round, term) = round_of_a(voters);
        for voted_for in [None, Some(NODE_B)] {
            let behind = voter_at(voters, term - NEXT_TERM_STEP, voted_for);
            assert!(is_granted(&behind, &round), "{voters:?}: an earlier vote for {voted_for:?} does not bind");
        }
    }
}
