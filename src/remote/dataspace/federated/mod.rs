//! Live `FederatedDataspaceShell` over `molten-dataspace-core`, Aspen-scoped `/iroh-gossip/1`
//! (`iroh_gossip::proto::topic::State` with plaintext `PeerData` / `GossipAddressLookup` strictly
//! suppressed), and C1's per-recipient-scope `EncryptedSignedHintLookup`.
//!
//! All production code in this module is free of ambient filesystem calls
//! (`cap-std-store-authority` clean).
// r[impl molten.remote_dataspace.live_federated_mesh_sync]

#[path = "wire_reconcile.rs"]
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

pub use self::align::WireRangeBound;
pub use self::align::WireRangeBounds;
pub use self::align::WireRangeSummary;
pub use self::align::WireSignedDigest;
pub use self::driver::FederatedDataspaceShell;
pub use self::driver::FederatedShellAction;
pub use self::driver::PeerFacetRevocation;
pub use self::hints::AddressLeakAudit;
pub use self::hints::RebindHintRequest;
pub use self::hints::ScopedHintVault;
pub use self::hints::ScopedRebindHint;
pub use self::hints::audit_wire_bytes_for_plaintext_leak;
pub use self::hints::cluster_id;
pub use self::packet::FederatedGossipFrame;
pub use self::packet::FederatedShellError;
pub use self::packet::MAX_FEDERATED_FRAME_BYTES;
pub use self::packet::WireAssertion;
pub use self::packet::WireFacetFence;
pub use self::packet::WireTombstone;
pub use self::packet::decode_frame;
pub use self::packet::encode_frame;
pub use self::packet::sign_digest;
pub use self::packet::verify_signed_digest;
pub use self::rumor::AspenGossipDriver;
pub use self::rumor::FEDERATED_GOSSIP_ALPN;
pub use self::rumor::GossipInboundAction;
pub use self::rumor::GossipOutboundAction;
pub use self::rumor::GossipPeerKey;
pub use self::rumor::PeerDataSuppressionStats;
pub use self::rumor::peer_key_for_node;
