//! Raft §4.1 dynamic single-server membership reconfiguration (`live-raft-dynamic-v1`).
//!
//! Pure `#![no_std]` + `alloc` state machine enforcing:
//! - Current-term commit barrier before proposing membership changes,
//! - At-most-one uncommitted configuration entry in flight,
//! - Durable canonical `(config_epoch, config_ref)` per configuration entry,
//! - Config-bound quorum rounds (`PreVote`, `RequestVote`, `AppendCommit`, `ReadProbe`) cancelling
//!   on config append, truncation, or snapshot install,
//! - Deterministic snapshot-boundary + retained-log-suffix membership reconstruction,
//! - Exact `recover-single-member-disk-loss` `C_auth` advancement with proven committed removal.
// r[impl molten.consensus.dynamic_membership_and_multiraft]

#[path = "reconfig/validate.rs"]
mod checks;
#[path = "reconfig/error.rs"]
mod fault;
#[path = "reconfig/replay/logops.rs"]
mod logops;
#[path = "reconfig/state/mod.rs"]
mod machine;
#[path = "reconfig/plan.rs"]
mod plan;
#[path = "reconfig/replay/rebuild.rs"]
mod rebuild;
#[path = "reconfig/replay/reconstruct.rs"]
mod replay;
#[path = "reconfig/rounds.rs"]
mod rounds;
#[path = "reconfig/types.rs"]
mod types;

pub use fault::*;
pub use logops::*;
pub use machine::*;
pub use plan::*;
pub use rebuild::*;
pub use replay::*;
pub use rounds::*;
pub use types::*;
