//! Live Multi-Raft group multiplexing and `live-raft-dynamic-v1` single-server (§4.1)
//! reconfiguration + verified learner catch-up shell over `molten-raft-core` and
//! group-scoped Redb namespaces.
// r[impl molten.consensus.dynamic_membership_and_multiraft]
// r[impl molten.consensus.live_raft_static_voter_counts]

#[path = "learner.rs"]
mod catchup;
#[path = "persist.rs"]
mod commit;
#[path = "host.rs"]
mod mux;
mod registration;
mod types;

#[cfg(test)]
mod tests;

pub use catchup::LearnerCatchUpReceipt;
pub use catchup::LearnerSnapshotBundle;
pub use catchup::build_learner_install_event;
pub use catchup::ensure_learner_caught_up_for_promotion;
pub use catchup::verify_learner_snapshot_bundle;
pub use mux::MultiRaftNodeHost;
pub use types::MultiRaftGroupConfig;
pub use types::MultiRaftReconfigReceipt;
pub use types::MultiRaftRuntimeError;
pub use types::MultiRaftStepReport;
pub use types::ReconfigAuthorization;
pub use types::ScopedWireFrame;
