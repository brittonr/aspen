//! Root facade of the single-process control registry (`quorum` / `raft_control_plane`).
//!
//! The registry itself is the `no_std` kernel `molten_coordination_core::roster`; this module
//! re-exports its types and keeps the shell around it: functions under their old names returning
//! `molten_node_host::error::Result`, the text [`TextCommandScreen`] proposals classify unknown
//! commands with, the serde form of [`ClusterConsensusConfig`], and Redb persistence.

mod durable;
mod ops;
mod tuning;

#[cfg(test)]
type PackedValue = molten_preserves_core::model::PackedValue;
#[cfg(test)]
type Failure = molten_node_host::error::Failure;

#[cfg(test)]
mod golden;
#[cfg(test)]
mod tests;

pub use durable::ControlRegistryStoreStatus;
pub use durable::control_registry_store_status;
pub use durable::persist_control_registry;
pub use molten_coordination_core::roster::shapes::*;
pub use molten_coordination_core::vocab::READ_CONSISTENCY_LINEARIZABLE;
pub use molten_coordination_core::vocab::READ_CONSISTENCY_LOCAL_COMMITTED;
pub use molten_coordination_core::vocab::READ_CONSISTENCY_LOCAL_STALE;
pub use ops::*;
pub use tuning::*;
