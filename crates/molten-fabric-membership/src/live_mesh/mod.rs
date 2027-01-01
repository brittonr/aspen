//! Live `LiveRosterSource` separating advisory authenticated peer probes
//! (`AdvisoryProbeObservation`, strictly non-authoritative) from Raft-committed
//! authoritative membership and placement epochs (`AuthoritativeRosterEpoch`).
// r[impl molten.fabric_membership.live_liveness_and_epoch_placement]

#[path = "auth.rs"]
mod keyring;
mod provider;
#[path = "epoch_commit/mod.rs"]
mod quorum;
mod types;

#[cfg(test)]
mod tests;

pub use keyring::*;
pub use provider::LiveRosterSource;
pub use types::*;
