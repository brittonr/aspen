//! Live `MeshMembershipProvider` separating advisory authenticated peer probes
//! (`AdvisoryProbeObservation`, strictly non-authoritative) from Raft-committed
//! authoritative membership and placement epochs (`AuthoritativeMembershipEpoch`).
// r[impl molten.fabric_membership.live_liveness_and_epoch_placement]

#[path = "auth.rs"]
mod keyring;
mod provider;
#[path = "epoch_commit/mod.rs"]
mod quorum;
mod types;

#[cfg(test)]
mod tests;

pub use keyring::EpochDigestInput;
pub use keyring::PeerProbeAuthRegistry;
pub use keyring::PeerProbeSignRequest;
pub use keyring::canonical_epoch_digest;
pub use keyring::canonical_proposal_digest;
pub use keyring::sign_peer_probe;
pub use keyring::verify_peer_probe;
pub use provider::MeshMembershipProvider;
pub use types::AdvisoryAuthorityClaim;
pub use types::AdvisoryProbeObservation;
pub use types::AuthoritativeMembershipEpoch;
pub use types::EpochTransitionKind;
pub use types::EpochTransitionProposal;
pub use types::LiveMeshError;
pub use types::LivenessWindowConfig;
pub use types::PeerProbeKind;
pub use types::PlacementAuthorityDecision;
pub use types::RaftEpochCommitProof;
pub use types::SignedPeerProbe;
