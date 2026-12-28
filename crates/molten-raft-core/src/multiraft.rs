//! Deterministic Multi-Raft group routing for Aspen (`#![no_std]` + `alloc`).
//!
//! Multiplexes multiple independent Raft consensus groups (`ControlPlane`, `Vault`, `Schedules`,
//! `Dataspace`, `KilnFleet`, `Custom(u64)`) keyed by `(group_id, profile_id, generation)` on a
//! single node without cross-group or cross-profile bleed.
// r[impl molten.consensus.dynamic_membership_and_multiraft]
// r[impl molten.consensus.live_raft_static_voter_counts]

mod error;
mod router;
mod types;

pub use error::MultiRaftError;
pub use router::MultiRaftRouter;
pub use types::MAX_MULTIRAFT_GROUPS;
pub use types::MultiRaftEnvelope;
pub use types::MultiRaftGroupEntry;
pub use types::MultiRaftGroupId;
pub use types::MultiRaftGroupSummary;
pub use types::MultiRaftRoutingKey;
pub use types::MultiRaftStepOutput;
