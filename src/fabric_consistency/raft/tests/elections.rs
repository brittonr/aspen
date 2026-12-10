use super::*;

/// Fire `candidate`'s election timer and deliver its pre-vote to each of `granters`, whose grants
/// complete a quorum: the step that starts the real election and sends its vote requests.
pub(crate) fn campaign(candidate: &ReplicaState, granters: &[&ReplicaState]) -> ReplicaTransition {
    let round = apply_replica_event(candidate, ReplicaEvent::ElectionTimeout {
        timer_ref: candidate.active_election_timer_ref.clone(),
    })
    .expect("pre-vote round");
    let mut step = round.clone();
    for granter in granters {
        let request = sent_envelope_to(&round, &granter.node_id);
        let answer = apply_replica_event(granter, ReplicaEvent::Message { envelope: request }).expect("pre-vote");
        let grant = sent_envelope_to(&answer, &candidate.node_id);
        step = apply_replica_event(&step.next, ReplicaEvent::Message { envelope: grant }).expect("pre-vote grant");
    }
    assert_eq!(step.next.role, ReplicaRole::Candidate, "the pre-votes complete a quorum");
    step
}

pub(in super::super) fn elect_node_a() -> (ReplicaState, ReplicaState) {
    let group = active_group();
    let node_a = started_state(&group, NODE_A);
    let node_b = started_state(&group, NODE_B);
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

/// Commit the leader's election no-op through `follower`, as the leader's first heartbeat round
/// does; returns the leader and follower after the commit.
pub(in super::super) fn commit_leader_noop(
    leader: &ReplicaState,
    follower: &ReplicaState,
) -> (ReplicaState, ReplicaState) {
    let heartbeat = apply_replica_event(leader, ReplicaEvent::HeartbeatTimeout).expect("no-op heartbeat");
    let append = sent_envelope_to(&heartbeat, &follower.node_id);
    let replicated = apply_replica_event(follower, ReplicaEvent::Message { envelope: append }).expect("no-op append");
    let response = sent_envelope_to(&replicated, &leader.node_id);
    let committed =
        apply_replica_event(&heartbeat.next, ReplicaEvent::Message { envelope: response }).expect("no-op commit");
    (committed.next, replicated.next)
}

pub(in super::super) fn committed_leader() -> ReplicaState {
    let (leader, follower) = elect_node_a();
    let proposal = apply_replica_event(&leader, ReplicaEvent::Propose {
        request_ref: test_ref("committed-helper-request"),
        command_ref: test_ref("committed-helper-command"),
        command_schema_ref: test_ref("committed-helper-schema"),
    })
    .expect("helper proposal");
    let append = sent_envelope_to(&proposal, NODE_B);
    let replicated =
        apply_replica_event(&follower, ReplicaEvent::Message { envelope: append }).expect("helper follower append");
    let response = sent_envelope_to(&replicated, NODE_A);
    apply_replica_event(&proposal.next, ReplicaEvent::Message { envelope: response })
        .expect("helper majority commit")
        .next
}
