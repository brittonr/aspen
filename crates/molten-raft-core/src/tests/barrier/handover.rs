//! Deterministic failover simulation: a new leader whose log ends in an entry of an older term
//! serves a read-only workload once its election no-op commits, and not before. Before the no-op,
//! such a leader answered every linearizable read `Retryable` until some client write arrived in
//! its term.

use super::*;

const FAILOVER_READS: usize = 3;

/// Node A led term 1 and committed a write at index 2 with node B, which never learned that commit.
/// B then won term 2 with A's vote, after node C, which never heard from A, granted its pre-vote.
/// `elected` is B's winning transition.
struct Failover {
    old_leader: ReplicaState,
    elected: ReplicaTransition,
    write_index: u64,
}

fn failover() -> Failover {
    let (leader_a, follower_b) = support::elect_node_a();
    let write = propose(&leader_a, "failover-acknowledged-write");
    let replicated = deliver(&follower_b, &write);
    let committed = deliver(&write.next, &replicated);
    let write_index = committed.next.commit_index;
    assert_eq!(committed.next.log.last().map(|entry| entry.index), Some(write_index));
    assert_eq!(proposal_outcome_refs(&committed), [support::test_ref("failover-acknowledged-write")]);

    let campaign = support::campaign(&replicated.next, &[&started_state(support::NODE_C)]);
    let vote = deliver(&committed.next, &campaign);
    let elected = deliver(&campaign.next, &vote);
    assert_eq!(elected.next.role, ReplicaRole::Leader);
    assert!(elected.next.commit_index < write_index, "B never learned A's commit");
    Failover {
        old_leader: vote.next,
        elected,
        write_index,
    }
}

fn read(leader: &ReplicaState, label: &str) -> ReplicaTransition {
    apply(leader, ReplicaEvent::Read {
        request_ref: support::test_ref(label),
        mode: ReadMode::Linearizable,
    })
}

fn read_disposition(transition: &ReplicaTransition) -> Option<(ReadDisposition, u64)> {
    transition.effects.iter().find_map(|effect| match effect {
        ReplicaEffect::ReadOutcome {
            disposition,
            observed_index,
            ..
        } => Some((*disposition, *observed_index)),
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
        | ReplicaEffect::ProposalOutcome { .. }
        | ReplicaEffect::LifecycleChanged { .. } => None,
    })
}

// r[verify molten.consensus.linearizable_reads]
// r[verify molten.consensus.raft_replication_and_recovery_liveness]
#[test]
fn after_failover_a_read_only_workload_is_served_once_the_leader_noop_commits() {
    let Failover {
        old_leader,
        elected,
        write_index,
    } = failover();
    let new_term = elected.next.current_term;
    let noop_index = write_index + 1;

    // The winning step itself replicates the no-op; no client writes in the new term. The leader
    // serves the read-only workload once that append is acknowledged.
    let replicated = deliver(&old_leader, &elected);
    let committed = deliver(&elected.next, &replicated);
    let mut leader = committed.next.clone();
    let mut follower = replicated.next;
    for workload_read in 0..FAILOVER_READS {
        let started = read(&leader, &format!("failover-read-{workload_read}"));
        assert_eq!(read_disposition(&started), None, "the read waits for its quorum");
        let acknowledged = deliver(&follower, &started);
        let served = deliver(&started.next, &acknowledged);
        let (disposition, observed_index) = read_disposition(&served).expect("read outcome");
        assert_eq!(disposition, ReadDisposition::Current);
        assert!(observed_index >= write_index, "the read covers the write A acknowledged");
        leader = served.next;
        follower = acknowledged.next;
    }

    let noop = ReplicatedEntry::leader_noop(LogPosition {
        index: noop_index,
        term: new_term,
    });
    assert_eq!(leader.log.last(), Some(&noop), "the workload appended nothing after the no-op");
    // Both elections' no-ops sit within one duplicate window and share their refs.
    assert_eq!(leader.log.iter().filter(|entry| entry.is_leader_noop()).count(), 2);
    assert_eq!(committed.next.commit_index, noop_index);
    assert!(applied_entries(&committed).contains(&noop));
    assert!(!proposal_outcome_refs(&committed).contains(&LEADER_NOOP_REQUEST_REF));
    assert!(!committed.next.completed_requests.contains_key(LEADER_NOOP_REQUEST_REF));
}

// r[verify molten.consensus.linearizable_reads]
#[test]
fn after_failover_reads_stay_retryable_until_the_leader_noop_commits() {
    let Failover {
        old_leader, elected, ..
    } = failover();
    let noop_index = elected.next.log.last().expect("new leader no-op").index;
    let mut leader = elected.next.clone();
    for workload_read in 0..FAILOVER_READS {
        let retried = read(&leader, &format!("early-failover-read-{workload_read}"));
        assert!(matches!(read_disposition(&retried), Some((ReadDisposition::Retryable, _))));
        assert!(retried.next.pending_reads.is_empty());
        leader = retried.next;
    }

    // A heartbeat reaching only the lagging voter C, which lacks the prefix, commits nothing.
    let heartbeat = apply(&leader, ReplicaEvent::HeartbeatTimeout);
    let lagging = deliver(&support::started_state(support::NODE_C), &heartbeat);
    let refused = deliver(&heartbeat.next, &lagging);
    assert!(refused.next.commit_index < noop_index);
    let retried = read(&refused.next, "failover-read-after-a-refused-append");
    assert!(matches!(read_disposition(&retried), Some((ReadDisposition::Retryable, _))));

    // The no-op stored at A but not yet acknowledged is still not committed.
    let stored = deliver(&old_leader, &elected);
    assert_eq!(stored.next.log.last().map(|entry| entry.index), Some(noop_index));
    let retried = read(&retried.next, "failover-read-before-the-acknowledgement");
    assert!(matches!(read_disposition(&retried), Some((ReadDisposition::Retryable, _))));
}
