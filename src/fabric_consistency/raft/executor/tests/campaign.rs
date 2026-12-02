//! Executor tests of the election step: the timeout opens a pre-vote round, and the grant that
//! completes its quorum starts the real election through the same executor.

use super::*;

/// The executed pre-vote round of `state`'s election timeout and the executed step of
/// `granter`'s grant, which starts the real election. Both run through `ports`.
pub(super) async fn run_to_election(
    state: &ReplicaState,
    granter: &ReplicaState,
    ports: &mut RecordingPorts,
) -> (ExecutedReplicaTransition, ExecutedReplicaTransition) {
    let timeout = ReplicaEvent::ElectionTimeout {
        timer_ref: state.active_election_timer_ref.clone(),
    };
    let ReplicaExecutionOutcome::Applied(round) = execute_replica_event(state, timeout, ports).await else {
        panic!("message loss must not abort the pre-vote round");
    };
    let pre_vote = ports.sent.iter().find(|message| message.to == granter.node_id).expect("pre-vote").clone();
    let mut granter_ports = RecordingPorts::default();
    let answered =
        execute_replica_event(granter, ReplicaEvent::Message { envelope: pre_vote }, &mut granter_ports).await;
    assert!(matches!(answered, ReplicaExecutionOutcome::Applied(_)), "{answered:?}");
    let grant = granter_ports.sent.pop().expect("pre-vote grant");
    let outcome = execute_replica_event(&round.next, ReplicaEvent::Message { envelope: grant }, ports).await;
    let ReplicaExecutionOutcome::Applied(election) = outcome else {
        panic!("message loss must not abort the election");
    };
    (round, election)
}

// r[verify molten.fabric_consistency.live_service_ports]
// r[verify molten.consensus.raft_pre_vote]
#[tokio::test]
async fn election_persists_its_vote_before_sending_and_clears_intent_after_success() {
    let group = super::tests::active_group();
    let state = super::tests::started_state(&group, super::tests::NODE_A);
    let mut ports = RecordingPorts::default();
    let granter = super::tests::started_state(&group, super::tests::NODE_B);
    let (round, applied) = run_to_election(&state, &granter, &mut ports).await;
    assert_eq!(round.next.current_term, state.current_term, "the pre-vote round keeps the term");
    assert_eq!(round.next.voted_for, state.voted_for, "the pre-vote round keeps the vote");

    let round_effects = ports.executed.iter().position(|kind| *kind == ReplicaEffectKind::ArmElectionTimer);
    let round_effects = &ports.executed[..=round_effects.expect("the round re-arms its timer")];
    assert!(!round_effects.contains(&ReplicaEffectKind::PersistHardState), "the pre-vote round persists nothing");
    let election = &ports.executed[round_effects.len()..];
    let first_send = election.iter().position(|kind| *kind == ReplicaEffectKind::Send).expect("vote requests");
    assert!(election[..first_send].contains(&ReplicaEffectKind::PersistHardState));
    assert_eq!(
        ports.hard_states.first(),
        Some(&(applied.next.current_term, Some(applied.next.node_id.clone()), true))
    );
    assert_eq!(ports.hard_states.last(), Some(&(applied.next.current_term, applied.next.voted_for.clone(), false)));
    assert_eq!(applied.next.role, ReplicaRole::Candidate);
}

// r[verify molten.consensus.raft_timer_lifecycle_safety]
// r[verify molten.consensus.raft_pre_vote]
#[tokio::test]
async fn election_arms_carry_the_planned_term_role_and_whether_the_timer_fired() {
    let group = super::tests::active_group();
    let state = super::tests::started_state(&group, super::tests::NODE_A);
    let mut ports = RecordingPorts::default();
    let granter = super::tests::started_state(&group, super::tests::NODE_B);
    let (round, candidate) = run_to_election(&state, &granter, &mut ports).await;
    let fired = ElectionArm {
        term: round.next.current_term,
        role: ReplicaRole::Follower,
        is_after_timeout: true,
    };
    let started = ElectionArm {
        term: candidate.next.current_term,
        role: ReplicaRole::Candidate,
        is_after_timeout: false,
    };
    assert_eq!(ports.election_arms, vec![fired, started]);

    let (leader, follower) = super::tests::elect_node_a();
    let proposal = apply_replica_event(&leader, ReplicaEvent::Propose {
        request_ref: super::tests::test_ref("arm-request"),
        command_ref: super::tests::test_ref("arm-command"),
        command_schema_ref: super::tests::test_ref("arm-schema"),
    })
    .expect("proposal plan");
    let append = super::tests::sent_envelope_to(&proposal, &follower.node_id);
    let mut ports = RecordingPorts::default();
    let replicated = execute_replica_event(&follower, ReplicaEvent::Message { envelope: append }, &mut ports).await;
    assert!(matches!(replicated, ReplicaExecutionOutcome::Applied(_)), "{replicated:?}");
    let kept = ElectionArm {
        term: follower.current_term,
        role: ReplicaRole::Follower,
        is_after_timeout: false,
    };
    assert_eq!(ports.election_arms, vec![kept], "a leader message re-arms without a fired timer");
}
