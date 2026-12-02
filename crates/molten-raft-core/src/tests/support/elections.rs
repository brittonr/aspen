//! Elections as the kernel runs them: a pre-vote round first, then the real election.

use super::*;

/// Fire `candidate`'s current election timer: the step that opens its pre-vote round.
pub fn time_out(candidate: &ReplicaState) -> ReplicaTransition {
    apply_replica_event(candidate, ReplicaEvent::ElectionTimeout {
        timer_ref: candidate.active_election_timer_ref.clone(),
    })
    .expect("election timeout")
}

/// Fire `candidate`'s election timer and deliver its pre-vote to each of `granters`, each of which
/// must grant without changing its own state; the last grant completes a quorum. Returns the step
/// that starts the real election.
pub fn campaign(candidate: &ReplicaState, granters: &[&ReplicaState]) -> ReplicaTransition {
    let round = time_out(candidate);
    let mut step = round.clone();
    for granter in granters {
        assert!(step.next.pre_vote.is_some(), "a quorum granted before {} answered", granter.node_id);
        let answer = apply_replica_event(granter, ReplicaEvent::Message {
            envelope: sent_envelope_to(&round, &granter.node_id),
        })
        .expect("pre-vote answer");
        assert_eq!(&answer.next, *granter, "answering a pre-vote changes no state");
        let response = sent_envelope_to(&answer, &candidate.node_id);
        assert!(
            matches!(response.message, Message::PreVoteResponse { granted: true, .. }),
            "{} refused the pre-vote",
            granter.node_id
        );
        step = apply_replica_event(&step.next, ReplicaEvent::Message { envelope: response }).expect("pre-vote grant");
    }
    assert_eq!(step.next.role, ReplicaRole::Candidate, "the grants complete a quorum");
    step
}

pub fn elect_node_a() -> (ReplicaState, ReplicaState) {
    let node_a = started_state(NODE_A);
    let node_b = started_state(NODE_B);
    let election = campaign(&node_a, &[&node_b]);
    let vote_request = sent_envelope_to(&election, NODE_B);
    let vote =
        apply_replica_event(&node_b, ReplicaEvent::Message { envelope: vote_request }).expect("node B vote response");
    let vote_response = sent_envelope_to(&vote, NODE_A);
    let leader = apply_replica_event(&election.next, ReplicaEvent::Message {
        envelope: vote_response,
    })
    .expect("node A leadership");
    assert_eq!(leader.next.role, ReplicaRole::Leader);
    (leader.next, vote.next)
}
