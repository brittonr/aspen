//! Live `MeshMembershipProvider` separating advisory authenticated peer probes
//! (`AdvisoryProbeObservation`, strictly non-authoritative) from Raft-committed
//! authoritative membership and placement epochs (`AuthoritativeMembershipEpoch`).
// r[impl molten.fabric_membership.live_liveness_and_epoch_placement]

mod auth;
mod epoch_commit;
mod provider;
mod types;

#[cfg(test)]
mod tests;

pub use auth::EpochDigestInput;
pub use auth::PeerProbeAuthRegistry;
pub use auth::PeerProbeSignRequest;
pub use auth::canonical_epoch_digest;
pub use auth::canonical_proposal_digest;
pub use auth::sign_peer_probe;
pub use auth::verify_peer_probe;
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
