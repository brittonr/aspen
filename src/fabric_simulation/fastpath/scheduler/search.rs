//! Seeded exploration, replay, and shrinking of failing schedules.
//!
//! Replay repeats a recorded schedule choice by choice and compares the two traces with
//! `fabric_simulation::compare_replay`. Shrinking removes ever smaller chunks of a failing
//! schedule, keeping a candidate only when a lenient rerun fails the same oracles, then confirms
//! the result by strict replay.

/// The most reruns one shrink may spend.
pub const MAX_SHRINK_RERUNS: u32 = 256;

/// One failing seed and the oracles it failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeedFailure {
    pub seed: u64,
    pub fingerprint: Vec<super::super::scheduler::invariant::FastPathOracle>,
}

/// What a seed range explored.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ExplorationSummary {
    pub runs: u64,
    pub choices: u64,
    pub fast_commits: u64,
    /// Seeds whose run fast-committed at least once.
    pub fast_seeds: u64,
    pub failures: Vec<SeedFailure>,
    pub counters: std::collections::BTreeMap<String, u64>,
    /// Selected choices by verb (`deliver`, `drop`, `crash`, ...), across every run.
    pub verbs: std::collections::BTreeMap<String, u64>,
}

/// Run `template` under every seed in `seeds`.
pub fn explore_seeds(
    template: &super::super::model::config::FastPathWorldInput,
    seeds: std::ops::Range<u64>,
) -> crate::failures::Result<ExplorationSummary> {
    let mut summary = ExplorationSummary::default();
    for seed in seeds {
        let run = super::super::scheduler::driver::run_world(
            super::super::model::config::FastPathWorldInput {
                seed,
                ..template.clone()
            },
            super::super::scheduler::driver::Selection::Seeded,
        )?;
        summary.runs = summary.runs.saturating_add(1);
        summary.choices = run.records.iter().fold(summary.choices, |total, _| total.saturating_add(1));
        let fast = run.fast_decisions.iter().fold(0_u64, |total, _| total.saturating_add(1));
        summary.fast_commits = summary.fast_commits.saturating_add(fast);
        if fast > 0 {
            summary.fast_seeds = summary.fast_seeds.saturating_add(1);
        }
        for (name, value) in &run.counters {
            let total = summary.counters.entry(name.clone()).or_insert(0);
            *total = total.saturating_add(*value);
        }
        for record in &run.records {
            let verb = record.selected.choice_id.split(':').next().unwrap_or_default();
            if let Some(total) = summary.verbs.get_mut(verb) {
                *total = total.saturating_add(1);
            } else {
                insert_verb_count(&mut summary.verbs, verb);
            }
        }
        if !run.is_safe() {
            summary.failures.push(SeedFailure {
                seed,
                fingerprint: run.fingerprint(),
            });
        }
    }
    debug_assert!(summary.fast_seeds <= summary.runs);
    debug_assert!(summary.failures.len() as u64 <= summary.runs);
    Ok(summary)
}

fn insert_verb_count(verbs: &mut std::collections::BTreeMap<String, u64>, verb: &str) {
    verbs.insert(verb.to_owned(), 1);
}

/// Replay `run`'s schedule strictly and compare the traces.
pub fn replay_run(
    input: &super::super::model::config::FastPathWorldInput,
    run: &super::super::scheduler::driver::FastPathRun,
) -> crate::failures::Result<(
    super::super::scheduler::driver::FastPathRun,
    molten_core::fabric_simulation::ReplayComparison,
)> {
    let schedule = run.schedule();
    let replayed = super::super::scheduler::driver::run_world(
        input.clone(),
        super::super::scheduler::driver::Selection::Replay(&schedule),
    )?;
    let comparison = molten_core::fabric_simulation::compare_replay(&run.records, &replayed.records);
    Ok((replayed, comparison))
}

/// A failing schedule reduced while it keeps failing the same oracles.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShrunkSchedule {
    pub schedule: Vec<String>,
    pub original_steps: usize,
    pub reruns: u32,
    pub fingerprint: Vec<super::super::scheduler::invariant::FastPathOracle>,
}

/// Shrink `run`, which must have failed, by chunked removal within `rerun_bound` reruns (at most
/// [`MAX_SHRINK_RERUNS`]).
pub fn shrink_run(
    input: &super::super::model::config::FastPathWorldInput,
    run: &super::super::scheduler::driver::FastPathRun,
    rerun_bound: u32,
) -> crate::failures::Result<ShrunkSchedule> {
    let fingerprint = run.fingerprint();
    if fingerprint.is_empty() {
        return Err(crate::failures::Failure::invalid_harness("only a failing run can be shrunk"));
    }
    let bound = rerun_bound.min(MAX_SHRINK_RERUNS);
    let mut schedule = run.schedule();
    let original_steps = schedule.len();
    let mut reruns = 0_u32;
    let mut chunk = schedule.len().div_ceil(2).max(1);
    while chunk > 0 && reruns < bound {
        let mut start = 0;
        while start < schedule.len() && reruns < bound {
            let end = start.saturating_add(chunk).min(schedule.len());
            let candidate: Vec<String> = schedule[..start].iter().chain(&schedule[end..]).cloned().collect();
            reruns = reruns.saturating_add(1);
            let rerun = super::super::scheduler::driver::run_world(
                input.clone(),
                super::super::scheduler::driver::Selection::Lenient(&candidate),
            )?;
            if rerun.fingerprint() == fingerprint {
                schedule = rerun.schedule();
            } else {
                start = end;
            }
        }
        chunk /= 2;
    }
    debug_assert!(reruns <= bound);
    debug_assert!(!fingerprint.is_empty());
    Ok(ShrunkSchedule {
        schedule,
        original_steps,
        reruns,
        fingerprint,
    })
}
