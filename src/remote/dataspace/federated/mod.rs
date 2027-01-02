//! Live `FederatedDataspaceShell` over `molten-dataspace-core`, Aspen-scoped `/iroh-gossip/1`
//! (`iroh_gossip::proto::topic::State` with plaintext `PeerData` / `GossipAddressLookup` strictly
//! suppressed), and C1's per-recipient-scope `EncryptedSignedHintLookup`.
//!
//! All production code in this module is free of ambient filesystem calls
//! (`cap-std-store-authority` clean).
// r[impl molten.remote_dataspace.live_federated_mesh_sync]

#[path = "reconcile.rs"]
mod align;
#[path = "shell.rs"]
mod driver;
mod hints;
#[path = "frame.rs"]
mod packet;
#[path = "gossip.rs"]
mod rumor;
mod sync;
#[cfg(test)]
mod tests;

mod driver_exports {
    pub use super::align::WireRangeBound;
    pub use super::align::WireRangeBounds;
    pub use super::align::WireRangeSummary;
    pub use super::align::WireSignedDigest;
    pub use super::driver::FederatedDataspaceShell;
    pub use super::driver::FederatedShellAction;
    pub use super::driver::PeerFacetRevocation;
    pub use super::hints::AddressLeakAudit;
    pub use super::hints::RebindHintRequest;
    pub use super::hints::ScopedHintVault;
    pub use super::hints::ScopedRebindHint;
    pub use super::hints::audit_wire_bytes_for_plaintext_leak;
}

mod packet_exports {
    pub use super::hints::cluster_id;
    pub use super::packet::FederatedGossipFrame;
    pub use super::packet::FederatedShellError;
    pub use super::packet::MAX_FEDERATED_FRAME_BYTES;
    pub use super::packet::WireAssertion;
    pub use super::packet::WireFacetFence;
    pub use super::packet::WireTombstone;
    pub use super::packet::decode_frame;
    pub use super::packet::encode_frame;
    pub use super::packet::sign_digest;
    pub use super::packet::verify_signed_digest;
}

mod rumor_exports {
    pub use super::rumor::AspenGossipDriver;
    pub use super::rumor::FEDERATED_GOSSIP_ALPN;
    pub use super::rumor::GossipInboundAction;
    pub use super::rumor::GossipOutboundAction;
    pub use super::rumor::GossipPeerKey;
    pub use super::rumor::PeerDataSuppressionStats;
    pub use super::rumor::peer_key_for_node;
}

pub use self::driver_exports::*;
pub use self::packet_exports::*;
pub use self::rumor_exports::*;
