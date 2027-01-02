//! Seeded exploration over three and five replicas, replay, and shrinking.
//!
//! The fault profile spends a budget of every fault class; the steady profile keeps timers,
//! drops, duplicates, one crash and one storage exhaustion, so stable stretches fast-commit.

use super::schedules::*;
use super::*;

const EXPLORED_SEEDS: u64 = 48;
const DEFECT_SEEDS: u64 = 16;
const SHRINK_RERUNS: u32 = 48;

/// The heaviest explorations split their seeds in two halves so each test stays well under the
/// `deterministic` profile's per-test timeout; together the halves run every seed.
fn first_half(seeds: u64) -> core::ops::Range<u64> {
    0..seeds / 2
}

fn second_half(seeds: u64) -> core::ops::Range<u64> {
    seeds / 2..seeds
}

const STEADY_BUDGET: crate::fabric_simulation::fastpath::FaultBudget =
    crate::fabric_simulation::fastpath::FaultBudget {
        drops: 2,
        duplicates: 2,
        crashes: 1,
        partitions: 0,
        election_fires: 2,
        heartbeats: 32,
        storage_exhaustions: 1,
        cancellations: 0,
        drains: 0,
    };

fn summarize(
    template: super::super::FastPathWorldInput,
    seeds: core::ops::Range<u64>,
) -> crate::fabric_simulation::fastpath::ExplorationSummary {
    let summary =
        crate::fabric_simulation::fastpath::explore_seeds(&template, seeds.clone()).expect("seeded exploration");
    println!("{:?} {:?} {:?} {seeds:?}: {summary:#?}", template.voters, template.defect, template.budget);
    summary
}

/// Recoveries the fault profile must agree per two seeds. Before pre-vote it agreed 156 over three
/// voters' 48 seeds and 53 and 58 over five voters' halves of 24 (6.5 down to 4.4 per two seeds);
/// pre-vote removes the extra views that failed candidacies forced, so the floor is about two
/// thirds of the lowest.
const RECOVERIES_AGREED_PER_TWO_SEEDS: u64 = 3;

/// The fault profile keeps deposing leaders: views change often enough that stale-view storage
/// completions and installs are discarded, as they were before pre-vote.
fn assert_view_changes_explored(
    voters: molten_raft_core::model::StaticVoterCount,
    summary: &crate::fabric_simulation::fastpath::ExplorationSummary,
) {
    let counter = |name: &str| summary.counters.get(name).copied().unwrap_or(0);
    for name in [
        "acknowledge-discarded-stale",
        "persist-discarded-stale",
        "install-ignored-stale",
    ] {
        assert!(counter(name) > 0, "{voters:?}: no {name}: {summary:#?}");
    }
    let floor = summary.runs.saturating_mul(RECOVERIES_AGREED_PER_TWO_SEEDS) / 2;
    let agreed = counter("recovery-agreed");
    assert!(agreed > floor, "{voters:?}: {agreed} recoveries agreed, floor {floor}: {summary:#?}");
}

fn assert_fault_profile_safe(voters: molten_raft_core::model::StaticVoterCount, seeds: core::ops::Range<u64>) {
    let runs = seeds.end - seeds.start;
    let summary = summarize(super::super::FastPathWorldInput::seeded(voters, 0), seeds);
    assert_eq!(summary.runs, runs);
    assert!(summary.failures.is_empty(), "{voters:?}: {:?}", summary.failures);
    let verbs = [
        "deliver",
        "drop",
        "duplicate",
        "crash",
        "restart",
        "isolate",
        "heal",
        "timeout",
        "heartbeat",
        "submit",
        "cancel",
        "persist",
        "ack",
        "exhaust",
        "drain",
    ];
    for verb in verbs {
        assert!(summary.verbs.get(verb).is_some_and(|count| *count > 0), "{voters:?}: no {verb}: {summary:#?}");
    }
    assert_view_changes_explored(voters, &summary);
}

fn assert_steady_profile_fast_commits(voters: molten_raft_core::model::StaticVoterCount, seeds: core::ops::Range<u64>) {
    let template = super::super::FastPathWorldInput {
        budget: STEADY_BUDGET,
        ..super::super::FastPathWorldInput::seeded(voters, 0)
    };
    let summary = summarize(template, seeds);
    assert!(summary.failures.is_empty(), "{voters:?}: {:?}", summary.failures);
    assert!(summary.fast_seeds > 0, "{voters:?}: no seed fast-committed: {summary:#?}");
}

// r[verify molten.consensus.fast_path_acceleration.validation]
// r[verify molten.consensus.fast_path_acceleration.production_admission]
#[test]
fn seeded_three_replica_fault_exploration_keeps_every_oracle() {
    assert_fault_profile_safe(molten_raft_core::model::StaticVoterCount::Three, 0..EXPLORED_SEEDS);
}

// r[verify molten.consensus.fast_path_acceleration.validation]
// r[verify molten.consensus.fast_path_acceleration.production_admission]
#[test]
fn seeded_five_replica_fault_exploration_keeps_every_oracle_first_half() {
    assert_fault_profile_safe(molten_raft_core::model::StaticVoterCount::Five, first_half(EXPLORED_SEEDS));
}

// r[verify molten.consensus.fast_path_acceleration.validation]
#[test]
fn seeded_five_replica_fault_exploration_keeps_every_oracle_second_half() {
    assert_fault_profile_safe(molten_raft_core::model::StaticVoterCount::Five, second_half(EXPLORED_SEEDS));
}

// r[verify molten.consensus.fast_path_acceleration.validation]
#[test]
fn seeded_three_replica_steady_exploration_fast_commits_safely() {
    assert_steady_profile_fast_commits(molten_raft_core::model::StaticVoterCount::Three, 0..EXPLORED_SEEDS);
}

// r[verify molten.consensus.fast_path_acceleration.validation]
#[test]
fn seeded_five_replica_steady_exploration_fast_commits_safely_first_half() {
    assert_steady_profile_fast_commits(molten_raft_core::model::StaticVoterCount::Five, first_half(EXPLORED_SEEDS));
}

// r[verify molten.consensus.fast_path_acceleration.validation]
#[test]
fn seeded_five_replica_steady_exploration_fast_commits_safely_second_half() {
    assert_steady_profile_fast_commits(molten_raft_core::model::StaticVoterCount::Five, second_half(EXPLORED_SEEDS));
}

/// Seeded exploration with `defect` planted fails, if at all, only the oracle that defect breaks.
fn assert_defect_exploration(
    defect: super::super::FastPathDefect,
    oracle: crate::fabric_simulation::fastpath::FastPathOracle,
    seeds: &core::ops::Range<u64>,
) -> u64 {
    let mut caught = 0;
    for voters in molten_raft_core::model::StaticVoterCount::ALL {
        let template = super::super::FastPathWorldInput {
            defect: Some(defect),
            ..super::super::FastPathWorldInput::seeded(voters, 0)
        };
        let summary = summarize(template, seeds.clone());
        let unexpected = summary.failures.iter().find(|failure| failure.fingerprint != [oracle]);
        assert!(unexpected.is_none(), "{voters:?} {}: {unexpected:?}", defect.as_str());
        caught += u64::try_from(summary.failures.len()).expect("seed count");
    }
    caught
}

// r[verify molten.consensus.fast_path_acceleration.recovery]
#[test]
fn seeded_exploration_catches_resume_before_marker() {
    let caught = assert_defect_exploration(
        super::super::FastPathDefect::ResumeBeforeMarker,
        crate::fabric_simulation::fastpath::FastPathOracle::NoNewViewCommandBeforeMarker,
        &(0..DEFECT_SEEDS),
    );
    assert!(caught > 0, "no seed caught resume-before-marker");
}

/// Seeded runs rarely reach the schedules the other three defects need; their scripted schedules
/// in `negatives` are what catch them. Exploration only shows no other oracle fails.
fn assert_other_defects_fail_only_their_oracles(seeds: &core::ops::Range<u64>) {
    let defects = [
        (
            super::super::FastPathDefect::MissingProposerAcknowledgement,
            crate::fabric_simulation::fastpath::FastPathOracle::CommittedOrderAgreement,
        ),
        (
            super::super::FastPathDefect::ViewStraddledAcknowledgement,
            crate::fabric_simulation::fastpath::FastPathOracle::CommittedOrderAgreement,
        ),
        (
            super::super::FastPathDefect::AcknowledgeBeforePersist,
            crate::fabric_simulation::fastpath::FastPathOracle::Recoverability,
        ),
    ];
    debug_assert_eq!(defects.len(), 3);
    debug_assert!(seeds.start < seeds.end);
    for (defect, oracle) in defects {
        let caught = assert_defect_exploration(defect, oracle, seeds);
        println!("{} {seeds:?}: {caught} of {} seeds caught", defect.as_str(), (seeds.end - seeds.start) * 2);
    }
}

#[test]
fn seeded_exploration_of_the_other_defects_fails_only_their_oracles_first_half() {
    assert_other_defects_fail_only_their_oracles(&first_half(DEFECT_SEEDS));
}

#[test]
fn seeded_exploration_of_the_other_defects_fails_only_their_oracles_second_half() {
    assert_other_defects_fail_only_their_oracles(&second_half(DEFECT_SEEDS));
}

// r[verify molten.fabric_simulation.causal_exploration]
#[test]
fn a_seeded_run_replays_choice_for_choice() {
    for voters in molten_raft_core::model::StaticVoterCount::ALL {
        let input = super::super::FastPathWorldInput::seeded(voters, 7);
        let run = super::super::run_world(input.clone(), super::super::Selection::Seeded).expect("seeded run");
        let again = super::super::run_world(input.clone(), super::super::Selection::Seeded).expect("seeded rerun");
        assert_eq!(run, again, "{voters:?}: a seed is a function of its input");
        let (replayed, comparison) = crate::fabric_simulation::fastpath::replay_run(&input, &run).expect("replay");
        assert!(comparison.matches, "{voters:?}: {:?}", comparison.first_divergence);
        assert_eq!(replayed.final_state_ref, run.final_state_ref);
    }
}

#[test]
fn a_replay_of_an_ineligible_choice_diverges() {
    let input = super::super::FastPathWorldInput::scripted(molten_raft_core::model::StaticVoterCount::Three, 1);
    let schedule = vec!["deliver:request:op-0:client>node-0".to_owned()];
    assert!(super::super::run_world(input, super::super::Selection::Replay(&schedule)).is_err());
}

/// The first seed whose exploration run caught the planted defect shrinks, and the shrunk
/// schedule replays strictly to the same violation.
// r[verify molten.fabric_simulation.causal_exploration]
#[test]
fn a_seeded_failure_shrinks_and_replays_to_the_same_violation() {
    let template = super::super::FastPathWorldInput {
        defect: Some(super::super::FastPathDefect::ResumeBeforeMarker),
        ..super::super::FastPathWorldInput::seeded(molten_raft_core::model::StaticVoterCount::Three, 0)
    };
    let (input, failing) = (0..DEFECT_SEEDS)
        .map(|seed| super::super::FastPathWorldInput {
            seed,
            ..template.clone()
        })
        .map(|input| {
            (input.clone(), super::super::run_world(input, super::super::Selection::Seeded).expect("seeded run"))
        })
        .find(|(_, run)| !run.is_safe())
        .expect("a failing seed");
    let shrunk = crate::fabric_simulation::fastpath::shrink_run(&input, &failing, SHRINK_RERUNS).expect("shrink");
    println!(
        "seed {} shrunk {} of {} choices in {} reruns",
        input.seed,
        shrunk.schedule.len(),
        shrunk.original_steps,
        shrunk.reruns
    );
    assert!(shrunk.schedule.len() < shrunk.original_steps);
    assert_eq!(shrunk.fingerprint, failing.fingerprint());
    let replayed = super::super::run_world(input.clone(), super::super::Selection::Replay(&shrunk.schedule))
        .expect("strict replay");
    assert_eq!(replayed.fingerprint(), failing.fingerprint(), "{}", describe(&replayed));
    let again =
        super::super::run_world(input, super::super::Selection::Replay(&shrunk.schedule)).expect("second replay");
    assert!(molten_core::fabric_simulation::compare_replay(&replayed.records, &again.records).matches);
}

#[test]
fn a_scripted_failure_shrinks_and_only_a_failing_run_shrinks() {
    let input = super::super::FastPathWorldInput {
        defect: Some(super::super::FastPathDefect::ViewStraddledAcknowledgement),
        ..super::super::FastPathWorldInput::scripted(molten_raft_core::model::StaticVoterCount::Five, 2)
    };
    let failing = super::super::run_world(input.clone(), super::super::Selection::Script(&view_straddle_five()))
        .expect("failing run");
    let shrunk = crate::fabric_simulation::fastpath::shrink_run(&input, &failing, SHRINK_RERUNS).expect("shrink");
    assert!(shrunk.schedule.len() < shrunk.original_steps);
    let replayed = super::super::run_world(input.clone(), super::super::Selection::Replay(&shrunk.schedule))
        .expect("strict replay");
    assert_eq!(replayed.fingerprint(), failing.fingerprint(), "{}", describe(&replayed));
    let safe_input = super::super::FastPathWorldInput::scripted(molten_raft_core::model::StaticVoterCount::Three, 2);
    let safe =
        super::super::run_world(safe_input.clone(), super::super::Selection::Script(&non_conflicting_fast_commit()))
            .expect("safe run");
    assert!(crate::fabric_simulation::fastpath::shrink_run(&safe_input, &safe, SHRINK_RERUNS).is_err());
}
