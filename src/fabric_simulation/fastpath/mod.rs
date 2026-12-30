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

pub use self::model::cluster::FastDecision;
pub use self::model::cluster::FastPathWorld;
pub use self::model::config::FastPathDefect;
pub use self::model::config::FastPathWorldInput;
pub use self::model::config::FaultBudget;
pub use self::model::config::MAX_FAULT_ACTIVATIONS;
pub use self::model::config::MAX_WORLD_CHOICES;
pub use self::model::config::MAX_WORLD_OPERATIONS;
pub use self::model::config::WorldInputIssue;
pub use self::model::config::validate_world_input;
pub use self::scheduler::driver::Directive;
pub use self::scheduler::driver::FastPathRun;
pub use self::scheduler::driver::Selection;
pub use self::scheduler::driver::run_world;
pub use self::scheduler::invariant::FastPathOracle;
pub use self::scheduler::invariant::OracleViolation;
pub use self::scheduler::search::ExplorationSummary;
pub use self::scheduler::search::MAX_SHRINK_RERUNS;
pub use self::scheduler::search::SeedFailure;
pub use self::scheduler::search::ShrunkSchedule;
pub use self::scheduler::search::explore_seeds;
pub use self::scheduler::search::replay_run;
pub use self::scheduler::search::shrink_run;
