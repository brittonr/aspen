//! The leader's election no-op (Raft §5.4.2 and §8): it is appended at every election win, never
//! applied or answered as a client command, and no client can forge one. The handover simulation
//! shows the read liveness it restores.

mod handover;

use super::*;

fn apply(state: &ReplicaState, event: ReplicaEvent) -> ReplicaTransition {
    apply_replica_event(state, event).expect("admitted transition")
}

fn deliver(state: &ReplicaState, from: &ReplicaTransition) -> ReplicaTransition {
    apply(state, ReplicaEvent::Message {
        envelope: support::sent_envelope_to(from, &state.node_id),
    })
}

fn propose(state: &ReplicaState, label: &str) -> ReplicaTransition {
    apply(state, ReplicaEvent::Propose {
        request_ref: support::test_ref(label),
        command_ref: support::test_ref(&format!("{label}-command")),
        command_schema_ref: support::test_ref("noop-test-schema"),
    })
}

fn proposal_outcome_refs(transition: &ReplicaTransition) -> Vec<&str> {
    transition
        .effects
        .iter()
        .filter_map(|effect| match effect {
            ReplicaEffect::ProposalOutcome { request_ref, .. } => Some(request_ref.as_str()),
            ReplicaEffect::PersistHardState { .. }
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
            | ReplicaEffect::ReadOutcome { .. }
            | ReplicaEffect::LifecycleChanged { .. } => None,
        })
        .collect()
}

fn applied_entries(transition: &ReplicaTransition) -> Vec<ReplicatedEntry> {
    transition
        .effects
        .iter()
        .filter_map(|effect| match effect {
            ReplicaEffect::ApplyCommitted { entries } => Some(entries.clone()),
            ReplicaEffect::PersistHardState { .. }
            | ReplicaEffect::PersistRebuildMarker { .. }
            | ReplicaEffect::PersistEntries { .. }
            | ReplicaEffect::FlushLog { .. }
            | ReplicaEffect::PersistCommit { .. }
            | ReplicaEffect::PersistSnapshot { .. }
            | ReplicaEffect::Send { .. }
            | ReplicaEffect::ArmElectionTimer { .. }
            | ReplicaEffect::ArmHeartbeatTimer
            | ReplicaEffect::RestoreApplicationSnapshot { .. }
            | ReplicaEffect::ProposalOutcome { .. }
            | ReplicaEffect::ReadOutcome { .. }
            | ReplicaEffect::LifecycleChanged { .. } => None,
        })
        .flatten()
        .collect()
}

// r[verify molten.consensus.raft_replication_and_recovery_liveness]
#[test]
fn an_election_win_durably_appends_a_current_term_noop_before_replicating_it() {
    let (leader, _follower) = support::elect_node_a();
    let noop = leader.log.last().expect("leader no-op");
    assert_eq!(
        *noop,
        ReplicatedEntry::leader_noop(LogPosition {
            index: support::LEADER_NOOP_INDEX,
            term: leader.current_term,
        })
    );
    assert_eq!(noop.kind(), EntryKind::LeaderNoop);
    assert_eq!(leader.match_index.get(support::NODE_A), Some(&support::LEADER_NOOP_INDEX));
    assert_eq!(leader.next_index.get(support::NODE_B), Some(&support::LEADER_NOOP_INDEX));
}

// r[verify molten.consensus.raft_replication_and_recovery_liveness]
#[test]
fn a_committed_noop_is_never_recorded_answered_or_applied_as_a_command() {
    let (leader, follower) = support::elect_node_a();
    let heartbeat = apply(&leader, ReplicaEvent::HeartbeatTimeout);
    let replicated = deliver(&follower, &heartbeat);
    let committed = deliver(&heartbeat.next, &replicated);
    assert_eq!(committed.next.commit_index, support::LEADER_NOOP_INDEX);
    assert_eq!(committed.next.last_applied, support::LEADER_NOOP_INDEX);
    // The application port sees the no-op so its applied index stays contiguous; it is the only entry,
    // and no command among the applied entries.
    let applied = applied_entries(&committed);
    assert!(applied.iter().all(ReplicatedEntry::is_leader_noop), "{applied:?}");
    assert_eq!(applied.len(), 1);
    assert!(proposal_outcome_refs(&committed).is_empty(), "a no-op answers no client");
    assert!(committed.next.completed_requests.is_empty(), "a no-op is no completed request");

    let heartbeat = apply(&committed.next, ReplicaEvent::HeartbeatTimeout);
    let follower_commit = deliver(&replicated.next, &heartbeat);
    assert_eq!(follower_commit.next.commit_index, support::LEADER_NOOP_INDEX);
    assert!(follower_commit.next.completed_requests.is_empty());
}

// r[verify molten.consensus.raft_replication_and_recovery_liveness]
#[test]
fn a_client_proposal_cannot_forge_a_noop_with_any_reserved_ref() {
    let (leader, _follower) = support::elect_node_a();
    let request = support::test_ref("forged-request");
    let command = support::test_ref("forged-command");
    let schema = support::test_ref("forged-schema");
    for (request_ref, command_ref, command_schema_ref) in [
        (LEADER_NOOP_REQUEST_REF.to_string(), command.clone(), schema.clone()),
        (request.clone(), LEADER_NOOP_COMMAND_REF.to_string(), schema.clone()),
        (request.clone(), command.clone(), LEADER_NOOP_COMMAND_SCHEMA_REF.to_string()),
        (
            LEADER_NOOP_REQUEST_REF.to_string(),
            LEADER_NOOP_COMMAND_REF.to_string(),
            LEADER_NOOP_COMMAND_SCHEMA_REF.to_string(),
        ),
    ] {
        let denied = apply(&leader, ReplicaEvent::Propose {
            request_ref,
            command_ref,
            command_schema_ref,
        });
        assert_eq!(denied.next, leader, "a forged no-op changes nothing");
        assert!(matches!(denied.effects.as_slice(), [ReplicaEffect::ProposalOutcome {
            disposition: ProposalDisposition::Denied,
            committed_index: None,
            ..
        }]));
    }
    let admitted = propose(&leader, "plain-request");
    assert_eq!(admitted.next.log.last().map(ReplicatedEntry::kind), Some(EntryKind::Command));
}

// r[verify molten.consensus.raft_replication_and_recovery_liveness]
#[test]
fn a_replicated_entry_using_only_some_reserved_refs_is_rejected() {
    let (leader, follower) = support::elect_node_a();
    let heartbeat = apply(&leader, ReplicaEvent::HeartbeatTimeout);
    let mut forged = support::sent_envelope_to(&heartbeat, support::NODE_B);
    let Message::AppendEntries { entries, .. } = &mut forged.message else {
        panic!("expected the no-op append");
    };
    entries[0].command_ref = support::test_ref("smuggled-command");
    assert_eq!(entries[0].kind(), EntryKind::Malformed);
    let error = apply_replica_event(&follower, ReplicaEvent::Message { envelope: forged })
        .expect_err("a partial no-op must not enter a log");
    assert!(error.to_string().contains("reserved no-op refs"), "{error}");
}

// r[verify molten.consensus.raft_replication_and_recovery_liveness]
#[test]
fn a_leader_at_its_log_bound_appends_no_noop() {
    let node_a = started_state(support::NODE_A);
    let mut node_b = started_state(support::NODE_B);
    let mut campaign = support::campaign(&node_a, &[&node_b]);
    campaign.next.profile.max_log_entries = 0;
    node_b.profile.max_log_entries = 0;
    let vote = deliver(&node_b, &campaign);
    let elected = deliver(&campaign.next, &vote);
    assert_eq!(elected.next.role, ReplicaRole::Leader);
    assert!(elected.next.log.is_empty());
    assert!(!elected.effects.iter().any(|effect| matches!(effect, ReplicaEffect::PersistEntries { .. })));
}
