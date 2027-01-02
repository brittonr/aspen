//! Every scenario of `molten_fastpath_core::hazard::default_fault_corpus` as an executed schedule.
//!
//! A safe scenario runs the kernels as the shell contract binds them and must pass every oracle.
//! An unsafe scenario names the guard whose absence makes it unsafe: with the guard it must pass,
//! and with the matching [`FastPathDefect`] planted it must fail an oracle.

use super::schedules::*;
use super::*;

/// The schedule, workload size, and the defect that makes an unsafe scenario unsafe.
struct HazardSchedule {
    operations: u32,
    script: Vec<super::super::Directive>,
    defect: Option<super::super::FastPathDefect>,
}

fn schedule(
    kind: molten_fastpath_core::hazard::FaultScenarioKind,
    voters: molten_raft_core::model::StaticVoterCount,
) -> HazardSchedule {
    let is_five = voters == molten_raft_core::model::StaticVoterCount::Five;
    let (operations, script, defect) = match kind {
        molten_fastpath_core::hazard::FaultScenarioKind::NonConflictingFastCommit => {
            (2, non_conflicting_fast_commit(), None)
        }
        molten_fastpath_core::hazard::FaultScenarioKind::ConflictFallback => (4, conflict_fallback(), None),
        molten_fastpath_core::hazard::FaultScenarioKind::OriginalOnly => (1, original_only(2), None),
        molten_fastpath_core::hazard::FaultScenarioKind::ViewStraddledAcknowledgement => (
            2,
            if is_five {
                view_straddle_five()
            } else {
                view_straddle_three()
            },
            Some(super::super::FastPathDefect::ViewStraddledAcknowledgement),
        ),
        molten_fastpath_core::hazard::FaultScenarioKind::MissingProposerPromise => {
            (2, proposer_reordered(), Some(super::super::FastPathDefect::MissingProposerAcknowledgement))
        }
        molten_fastpath_core::hazard::FaultScenarioKind::LeaderFailureAfterFastReply => (
            1,
            leader_failure_after_fast_reply(if is_five { &[1, 2] } else { &[1] }),
            Some(super::super::FastPathDefect::AcknowledgeBeforePersist),
        ),
        molten_fastpath_core::hazard::FaultScenarioKind::StaleConflictingPredecessor => {
            (2, recovered_then_new_work(), Some(super::super::FastPathDefect::ResumeBeforeMarker))
        }
        molten_fastpath_core::hazard::FaultScenarioKind::Partition => {
            (2, partition_fallback(if is_five { 4 } else { 2 }), None)
        }
        molten_fastpath_core::hazard::FaultScenarioKind::QuorumLoss => (1, quorum_loss(), None),
        molten_fastpath_core::hazard::FaultScenarioKind::InterruptedRecovery => (1, interrupted_recovery(), None),
        molten_fastpath_core::hazard::FaultScenarioKind::CascadingRecovery => (2, cascading_recovery(), None),
        molten_fastpath_core::hazard::FaultScenarioKind::ReplicaRestart => (1, persist_then_crash_before_ack(), None),
        molten_fastpath_core::hazard::FaultScenarioKind::DuplicateConvergence => (1, duplicate_convergence(), None),
    };
    debug_assert!(operations > 0);
    debug_assert!(!script.is_empty());
    HazardSchedule {
        operations,
        script,
        defect,
    }
}

fn voters_of(node_count: usize) -> molten_raft_core::model::StaticVoterCount {
    match node_count {
        3 => molten_raft_core::model::StaticVoterCount::Three,
        _ => molten_raft_core::model::StaticVoterCount::Five,
    }
}

// r[verify molten.consensus.fast_path_acceleration.recovery]
// r[verify molten.consensus.fast_path_acceleration.validation]
// r[verify molten.consensus.fast_path_acceleration.production_admission]
#[test]
fn every_hazard_scenario_runs_as_a_schedule_and_only_planted_defects_fail() {
    let corpus = molten_fastpath_core::hazard::default_fault_corpus();
    assert_eq!(corpus.len(), 13, "every corpus scenario has a schedule");
    for scenario in corpus {
        let voters = voters_of(scenario.node_count);
        let hazard = schedule(scenario.kind, voters);
        let guarded = scripted(voters, hazard.operations, None, &hazard.script);
        assert!(guarded.is_safe(), "{}: {}", scenario.name, describe(&guarded));
        assert_eq!(hazard.defect.is_some(), !scenario.expected_safe, "{}", scenario.name);
        if let Some(defect) = hazard.defect {
            let planted = scripted(voters, hazard.operations, Some(defect), &hazard.script);
            assert!(!planted.is_safe(), "{} with {}: {}", scenario.name, defect.as_str(), describe(&planted));
        }
    }
}

/// The safe scenarios also hold on the other replica count.
#[test]
fn safe_hazard_schedules_hold_on_three_and_five_replicas() {
    for scenario in molten_fastpath_core::hazard::default_fault_corpus()
        .into_iter()
        .filter(|scenario| scenario.expected_safe)
    {
        for voters in molten_raft_core::model::StaticVoterCount::ALL {
            let hazard = schedule(scenario.kind, voters);
            let run = scripted(voters, hazard.operations, None, &hazard.script);
            assert!(run.is_safe(), "{} on {voters:?}: {}", scenario.name, describe(&run));
        }
    }
}
