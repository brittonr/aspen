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

use self::model::cluster;
use self::model::config;
use self::model::host;
use self::model::membership;
use self::model::names;
use self::model::wire;
use self::protocol::leader;
use self::protocol::replica;
use self::scheduler::choices;
use self::scheduler::driver;
use self::scheduler::invariant;
use self::scheduler::search;

#[cfg(test)]
mod tests;

pub use cluster::FastDecision;
pub use cluster::FastPathWorld;
pub use config::FastPathDefect;
pub use config::FastPathWorldInput;
pub use config::FaultBudget;
pub use config::MAX_FAULT_ACTIVATIONS;
pub use config::MAX_WORLD_CHOICES;
pub use config::MAX_WORLD_OPERATIONS;
pub use config::WorldInputIssue;
pub use config::validate_world_input;
pub use driver::Directive;
pub use driver::FastPathRun;
pub use driver::Selection;
pub use driver::run_world;
pub use invariant::FastPathOracle;
pub use invariant::OracleViolation;
pub use search::ExplorationSummary;
pub use search::MAX_SHRINK_RERUNS;
pub use search::SeedFailure;
pub use search::ShrunkSchedule;
pub use search::explore_seeds;
pub use search::replay_run;
pub use search::shrink_run;
