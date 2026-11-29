//! Negative fixtures: each planted defect must be caught by its oracle, and the same schedule
//! without it must pass. The positive persist-then-acknowledge crash schedule recovers its commit.

use super::schedules::*;
use super::*;

fn assert_caught(
    voters: molten_raft_core::model::StaticVoterCount,
    operations: u32,
    defect: super::super::FastPathDefect,
    script: &[super::super::Directive],
    oracle: crate::fabric_simulation::fastpath::FastPathOracle,
) -> super::super::FastPathRun {
    let guarded = scripted(voters, operations, None, script);
    assert!(guarded.is_safe(), "{voters:?} without {}: {}", defect.as_str(), describe(&guarded));
    let planted = scripted(voters, operations, Some(defect), script);
    assert!(
        planted.fingerprint().contains(&oracle),
        "{voters:?} with {} must fail {}: {}",
        defect.as_str(),
        oracle.as_str(),
        describe(&planted)
    );
    guarded
}

// r[verify molten.consensus.fast_path_acceleration.recovery]
#[test]
fn missing_proposer_acknowledgement_is_caught_on_five_replicas() {
    let guarded = assert_caught(
        molten_raft_core::model::StaticVoterCount::Five,
        2,
        super::super::FastPathDefect::MissingProposerAcknowledgement,
        &proposer_reordered(),
        crate::fabric_simulation::fastpath::FastPathOracle::CommittedOrderAgreement,
    );
    assert!(guarded.counter("fallback:MissingProposerAcknowledgement") > 0, "{}", describe(&guarded));
}

/// A three-replica superquorum is every replica, so it always contains the proposer.
// r[verify molten.consensus.fast_path_acceleration.recovery]
#[test]
fn three_replica_superquorum_always_holds_the_proposer() {
    let planted = scripted(
        molten_raft_core::model::StaticVoterCount::Three,
        2,
        Some(super::super::FastPathDefect::MissingProposerAcknowledgement),
        &proposer_reordered(),
    );
    assert!(planted.is_safe(), "{}", describe(&planted));
    assert!(planted.fast_decisions.is_empty(), "{}", describe(&planted));
}

// r[verify molten.consensus.fast_path_acceleration.recovery]
#[test]
fn view_straddled_acknowledgement_is_caught_on_three_and_five_replicas() {
    for (voters, script) in [
        (molten_raft_core::model::StaticVoterCount::Three, view_straddle_three()),
        (molten_raft_core::model::StaticVoterCount::Five, view_straddle_five()),
    ] {
        let guarded = assert_caught(
            voters,
            2,
            super::super::FastPathDefect::ViewStraddledAcknowledgement,
            &script,
            crate::fabric_simulation::fastpath::FastPathOracle::CommittedOrderAgreement,
        );
        assert!(guarded.fast_decisions.iter().all(|decision| decision.view != 1), "{}", describe(&guarded));
    }
}

// r[verify molten.consensus.fast_path_acceleration.recovery]
#[test]
fn resume_before_marker_is_caught_on_three_and_five_replicas() {
    for voters in molten_raft_core::model::StaticVoterCount::ALL {
        let guarded = assert_caught(
            voters,
            2,
            super::super::FastPathDefect::ResumeBeforeMarker,
            &recovered_then_new_work(),
            crate::fabric_simulation::fastpath::FastPathOracle::NoNewViewCommandBeforeMarker,
        );
        assert_eq!(guarded.committed[1], vec![0, 1], "{}", describe(&guarded));
    }
}

// r[verify molten.consensus.fast_path_acceleration.recovery]
#[test]
fn acknowledge_before_persist_is_caught_on_three_and_five_replicas() {
    for (voters, lost) in [
        (molten_raft_core::model::StaticVoterCount::Three, vec![1]),
        (molten_raft_core::model::StaticVoterCount::Five, vec![1, 2]),
    ] {
        let guarded = assert_caught(
            voters,
            1,
            super::super::FastPathDefect::AcknowledgeBeforePersist,
            &leader_failure_after_fast_reply(&lost),
            crate::fabric_simulation::fastpath::FastPathOracle::Recoverability,
        );
        let fast = crate::fabric_simulation::fastpath::FastDecision {
            view: 1,
            position: 1,
            operation: 0,
        };
        assert_eq!(guarded.fast_decisions, vec![fast], "{}", describe(&guarded));
        assert_eq!(guarded.committed[1], vec![0], "{}", describe(&guarded));
    }
}

/// A crash between the durable write and the acknowledgement loses only the acknowledgement.
// r[verify molten.consensus.fast_path_acceleration.recovery]
// r[verify molten.consensus.fast_path_acceleration.validation]
#[test]
fn persist_then_acknowledge_crash_schedule_keeps_the_command_recoverable() {
    for voters in molten_raft_core::model::StaticVoterCount::ALL {
        let run = scripted(voters, 1, None, &persist_then_crash_before_ack());
        assert!(run.is_safe(), "{voters:?}: {}", describe(&run));
        assert_eq!(run.committed[1], vec![0], "{voters:?}: {}", describe(&run));
        let is_fast = !run.fast_decisions.is_empty();
        assert_eq!(
            is_fast,
            voters == molten_raft_core::model::StaticVoterCount::Five,
            "{voters:?}: {}",
            describe(&run)
        );
    }
}
