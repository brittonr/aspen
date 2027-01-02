//! A dedicated deterministic world for the default-off consensus fast path.
//!
//! The world runs the same pure kernels the live shell binds: every replica steps
//! `molten-raft-core` through the canonical kernel binding, and the fast path beside it runs
//! `molten-fastpath-core`'s acceptance log, attempt collector, ordered recovery planner and
//! recovery gate. The acceleration view is the Raft term and the term's leader is its one active
//! proposer. A seeded or scripted scheduler picks one eligible choice per step: delivery in any
//! order, drop, duplicate, partition, crash and durable restart, election and heartbeat timers,
//! storage completion, storage exhaustion, client cancellation, and drain. After every choice the
//! TLA invariants of `ConsensusFastPath.tla` are judged as oracles over the committed Raft logs and
//! the fast decisions.
//!
//! Non-claims: this is a simulation of the kernels under a modeled shell. It does not exercise the
//! live shell, transport, disk, or clock; it admits nothing to production and claims no benefit.
//! The four [`FastPathDefect`]s exist only so negative fixtures can show the oracles catch them.

// Source files are grouped by responsibility under `model/`, `protocol/` and `scheduler/`; the
// module paths stay flat.
mod model;
mod protocol;
mod scheduler;

#[cfg(test)]
mod tests;

mod model_facade {
    pub use super::model::cluster::FastDecision;
    pub use super::model::cluster::FastPathWorld;
    pub use super::model::config::FastPathDefect;
    pub use super::model::config::FastPathWorldInput;
    pub use super::model::config::FaultBudget;
    pub use super::model::config::MAX_FAULT_ACTIVATIONS;
    pub use super::model::config::MAX_WORLD_CHOICES;
    pub use super::model::config::MAX_WORLD_OPERATIONS;
    pub use super::model::config::WorldInputIssue;
    pub use super::model::config::validate_world_input;
}

mod scheduler_facade {
    pub use super::scheduler::driver::Directive;
    pub use super::scheduler::driver::FastPathRun;
    pub use super::scheduler::driver::Selection;
    pub use super::scheduler::driver::run_world;
    pub use super::scheduler::invariant::FastPathOracle;
    pub use super::scheduler::invariant::OracleViolation;
}

mod search_facade {
    pub use super::scheduler::search::ExplorationSummary;
    pub use super::scheduler::search::MAX_SHRINK_RERUNS;
    pub use super::scheduler::search::SeedFailure;
    pub use super::scheduler::search::ShrunkSchedule;
    pub use super::scheduler::search::explore_seeds;
    pub use super::scheduler::search::replay_run;
    pub use super::scheduler::search::shrink_run;
}

pub use self::model_facade::*;
pub use self::scheduler_facade::*;
pub use self::search_facade::*;
