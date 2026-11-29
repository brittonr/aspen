//! Executed fast-path schedules: the hazard corpus, the negative fixtures, and seeded exploration.

mod config;
mod corpus;
mod explore;
mod negatives;
mod scenarios;
mod schedules;

pub(super) fn choose(pattern: &str) -> super::Directive {
    super::Directive::Choose(pattern.to_owned())
}

pub(super) fn settle() -> super::Directive {
    super::Directive::Settle(Vec::new())
}

pub(super) fn settle_holding(holds: &[&str]) -> super::Directive {
    super::Directive::Settle(holds.iter().map(|hold| (*hold).to_owned()).collect())
}

/// Fire `node`'s election timer and settle: it leads the next view once recovery resumes it.
pub(super) fn elect(node: usize) -> Vec<super::Directive> {
    vec![choose(&format!("timeout:node-{node}")), settle()]
}

pub(super) fn scripted(
    voters: molten_raft_core::model::StaticVoterCount,
    operations: u32,
    defect: Option<super::FastPathDefect>,
    script: &[super::Directive],
) -> super::FastPathRun {
    let input = super::FastPathWorldInput {
        defect,
        ..super::FastPathWorldInput::scripted(voters, operations)
    };
    super::run_world(input, super::Selection::Script(script)).expect("scripted run")
}

/// The schedule, decisions, commits, violations, and counters, for assertion messages.
pub(super) fn describe(run: &super::FastPathRun) -> String {
    format!(
        "schedule {:#?}\nfast {:?}\ncommitted {:?}\nviolations {:#?}\ncounters {:#?}",
        run.schedule(),
        run.fast_decisions,
        run.committed,
        run.violations,
        run.counters
    )
}
