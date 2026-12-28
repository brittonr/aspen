//! Live Multi-Raft group multiplexing and `live-raft-dynamic-v1` single-server (§4.1)
//! reconfiguration + verified learner catch-up shell over `molten-raft-core` and
//! group-scoped Redb namespaces.
// r[impl molten.consensus.dynamic_membership_and_multiraft]
// r[impl molten.consensus.live_raft_static_voter_counts]

mod host;
mod learner;
mod persist;
mod registration;
mod types;

#[cfg(test)]
mod tests;

pub use host::MultiRaftNodeHost;
pub use learner::LearnerCatchUpReceipt;
pub use learner::LearnerSnapshotBundle;
pub use learner::build_learner_install_event;
pub use learner::ensure_learner_caught_up_for_promotion;
pub use learner::verify_learner_snapshot_bundle;
pub use types::MultiRaftGroupConfig;
pub use types::MultiRaftReconfigReceipt;
pub use types::MultiRaftRuntimeError;
pub use types::MultiRaftStepReport;
pub use types::ReconfigAuthorization;
pub use types::ScopedWireFrame;
