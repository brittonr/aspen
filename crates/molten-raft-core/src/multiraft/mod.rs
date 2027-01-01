//! Deterministic Multi-Raft group routing for Aspen (`#![no_std]` + `alloc`).
//!
//! Multiplexes multiple independent Raft consensus groups (`ControlPlane`, `Vault`, `Schedules`,
//! `Dataspace`, `KilnFleet`, `Custom(u64)`) keyed by `(group_id, profile_id, generation)` on a
//! single node without cross-group or cross-profile bleed.
// r[impl molten.consensus.dynamic_membership_and_multiraft]
// r[impl molten.consensus.live_raft_static_voter_counts]

mod fault;
mod mux;
mod types;

pub use fault::GroupRouterError;
pub use mux::GroupRouter;
pub use types::ConsensusGroupId;
pub use types::GroupEntry;
pub use types::GroupEnvelope;
pub use types::GroupRoutingKey;
pub use types::GroupStepOutput;
pub use types::GroupSummary;
pub use types::MAX_MULTIRAFT_GROUPS;
