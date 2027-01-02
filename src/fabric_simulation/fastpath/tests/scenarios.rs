//! What the safe schedules decide, not only that they stay safe.

use super::schedules::*;
use super::*;

struct FastSlot {
    position: usize,
    operation: usize,
}

fn fast(view: u64, slot: FastSlot) -> crate::fabric_simulation::fastpath::FastDecision {
    crate::fabric_simulation::fastpath::FastDecision {
        view,
        position: slot.position,
        operation: slot.operation,
    }
}

fn safe_run(
    voters: molten_raft_core::model::StaticVoterCount,
    operations: u32,
    script: &[super::super::Directive],
) -> super::super::FastPathRun {
    let run = scripted(voters, operations, None, script);
    assert!(run.is_safe(), "{voters:?}: {}", describe(&run));
    run
}

// r[verify molten.consensus.fast_path_acceleration.dual_path]
// r[verify molten.consensus.fast_path_acceleration.validation]
#[test]
fn independent_operations_fast_commit_where_the_original_path_commits_them() {
    for voters in molten_raft_core::model::StaticVoterCount::ALL {
        let run = safe_run(voters, 2, &non_conflicting_fast_commit());
        assert_eq!(
            run.fast_decisions,
            vec![
                fast(1, FastSlot {
                    position: 1,
                    operation: 0
                }),
                fast(1, FastSlot {
                    position: 2,
                    operation: 1
                }),
            ],
            "{voters:?}: {}",
            describe(&run),
        );
        assert!(run.committed.iter().all(|log| *log == [0, 1]), "{voters:?}: {}", describe(&run));
    }
}

// r[verify molten.consensus.fast_path_acceleration.conflict_binding]
#[test]
fn a_conflicting_operation_is_withheld_and_commits_only_on_the_original_path() {
    for voters in molten_raft_core::model::StaticVoterCount::ALL {
        let run = safe_run(voters, 4, &conflict_fallback());
        assert_eq!(
            run.fast_decisions,
            vec![fast(1, FastSlot {
                position: 1,
                operation: 0
            })],
            "{voters:?}: {}",
            describe(&run),
        );
        assert!(run.counter("withheld:Conflict") > 0, "{voters:?}: {}", describe(&run));
        assert_eq!(run.committed[0], vec![0, 3], "{voters:?}: {}", describe(&run));
    }
}

/// Three replicas lose the fast path with one replica down; the base majority keeps committing.
// r[verify molten.consensus.fast_path_acceleration.compatibility]
#[test]
fn a_crashed_replica_of_three_leaves_only_the_original_path() {
    let run = safe_run(molten_raft_core::model::StaticVoterCount::Three, 1, &original_only(2));
    assert!(run.fast_decisions.is_empty(), "{}", describe(&run));
    assert_eq!(run.committed[0], vec![0], "{}", describe(&run));
}

// r[verify molten.consensus.fast_path_acceleration.recovery]
#[test]
fn late_acknowledgements_to_a_partitioned_leader_decide_what_recovery_already_kept() {
    let run = safe_run(molten_raft_core::model::StaticVoterCount::Five, 1, &partitioned_leader());
    assert_eq!(
        run.fast_decisions,
        vec![fast(1, FastSlot {
            position: 1,
            operation: 0
        })],
        "{}",
        describe(&run)
    );
    assert_eq!(run.committed[1], vec![0], "{}", describe(&run));
}

// r[verify molten.consensus.fast_path_acceleration.recovery]
#[test]
fn an_interrupted_recovery_is_carried_forward_by_the_next_view() {
    let run = safe_run(molten_raft_core::model::StaticVoterCount::Five, 1, &interrupted_recovery());
    assert_eq!(
        run.fast_decisions,
        vec![fast(1, FastSlot {
            position: 1,
            operation: 0
        })],
        "{}",
        describe(&run)
    );
    assert_eq!(run.committed[2], vec![0], "{}", describe(&run));
    assert!(run.counter("recovery-marker-committed") >= 2, "{}", describe(&run));
}

// r[verify molten.consensus.fast_path_acceleration.recovery]
#[test]
fn cascading_recoveries_keep_each_view_s_fast_commits_in_order() {
    let run = safe_run(molten_raft_core::model::StaticVoterCount::Five, 2, &cascading_recovery());
    assert_eq!(
        run.fast_decisions,
        vec![
            fast(1, FastSlot {
                position: 1,
                operation: 0
            }),
            fast(2, FastSlot {
                position: 2,
                operation: 1
            }),
        ],
        "{}",
        describe(&run),
    );
    assert_eq!(run.committed[2], vec![0, 1], "{}", describe(&run));
}

// r[verify molten.consensus.fast_path_acceleration.dual_path]
#[test]
fn duplicate_deliveries_converge_to_one_reply_and_one_application() {
    for voters in molten_raft_core::model::StaticVoterCount::ALL {
        let run = safe_run(voters, 1, &duplicate_convergence());
        assert_eq!(run.counter("reply-delivered"), 1, "{voters:?}: {}", describe(&run));
        assert!(run.counter("reply-suppressed") > 0, "{voters:?}: {}", describe(&run));
        assert!(run.counter("stage-refused:already-accepted") > 0, "{voters:?}: {}", describe(&run));
    }
}

// r[verify molten.consensus.fast_path_acceleration.validation]
#[test]
fn exhausted_storage_and_the_inflight_bound_withhold_without_losing_commits() {
    for voters in molten_raft_core::model::StaticVoterCount::ALL {
        let input = super::super::FastPathWorldInput {
            inflight_bound: 1,
            ..super::super::FastPathWorldInput::scripted(voters, 2)
        };
        let run = super::super::run_world(input, super::super::Selection::Script(&resource_exhaustion()))
            .expect("scripted run");
        assert!(run.is_safe(), "{voters:?}: {}", describe(&run));
        assert_eq!(run.counter("storage-exhausted"), 1, "{voters:?}: {}", describe(&run));
        assert!(run.counter("withheld:Fallback(InflightBoundExceeded)") > 0, "{voters:?}: {}", describe(&run));
        assert_eq!(run.committed[0], vec![0, 1], "{voters:?}: {}", describe(&run));
    }
}

// r[verify molten.consensus.fast_path_acceleration.validation]
#[test]
fn a_cancelled_request_commits_once_on_the_original_path_or_not_at_all() {
    for voters in molten_raft_core::model::StaticVoterCount::ALL {
        let run = safe_run(voters, 1, &cancellation());
        assert!(run.fast_decisions.is_empty(), "{voters:?}: {}", describe(&run));
        assert_eq!(run.committed[0], vec![0], "{voters:?}: {}", describe(&run));
    }
}

// r[verify molten.consensus.fast_path_acceleration.validation]
#[test]
fn draining_a_follower_or_the_leader_keeps_the_group_safe() {
    let follower = safe_run(molten_raft_core::model::StaticVoterCount::Five, 1, &drain(4));
    assert_eq!(
        follower.fast_decisions,
        vec![fast(1, FastSlot {
            position: 1,
            operation: 0
        })],
        "{}",
        describe(&follower)
    );
    let leader = safe_run(molten_raft_core::model::StaticVoterCount::Five, 1, &drain(0));
    assert_eq!(
        leader.fast_decisions,
        vec![fast(2, FastSlot {
            position: 1,
            operation: 0
        })],
        "{}",
        describe(&leader)
    );
    safe_run(molten_raft_core::model::StaticVoterCount::Three, 1, &drain(2));
}

// r[verify molten.consensus.fast_path_acceleration.validation]
#[test]
fn quorum_loss_commits_nothing_until_the_replicas_return() {
    let run = safe_run(molten_raft_core::model::StaticVoterCount::Three, 1, &quorum_loss());
    assert!(run.fast_decisions.is_empty(), "{}", describe(&run));
    assert_eq!(run.committed[0], vec![0], "{}", describe(&run));
}
