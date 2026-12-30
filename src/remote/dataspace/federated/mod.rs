//! Live `FederatedDataspaceShell` over `molten-dataspace-core`, Aspen-scoped `/iroh-gossip/1`
//! (`iroh_gossip::proto::topic::State` with plaintext `PeerData` / `GossipAddressLookup` strictly
//! suppressed), and C1's per-recipient-scope `EncryptedSignedHintLookup`.
//!
//! All production code in this module is free of ambient filesystem calls
//! (`cap-std-store-authority` clean).
// r[impl molten.remote_dataspace.live_federated_mesh_sync]

mod frame;
mod gossip;
mod hints;
mod shell;
mod sync;
#[cfg(test)]
mod tests;
mod wire_reconcile;

pub use self::frame::FederatedGossipFrame;
pub use self::frame::FederatedShellError;
pub use self::frame::MAX_FEDERATED_FRAME_BYTES;
pub use self::frame::WireAssertion;
pub use self::frame::WireFacetFence;
pub use self::frame::WireTombstone;
pub use self::frame::decode_frame;
pub use self::frame::encode_frame;
pub use self::frame::sign_digest;
pub use self::frame::verify_signed_digest;
pub use self::gossip::AspenGossipDriver;
pub use self::gossip::FEDERATED_GOSSIP_ALPN;
pub use self::gossip::GossipInboundAction;
pub use self::gossip::GossipOutboundAction;
pub use self::gossip::GossipPeerKey;
pub use self::gossip::PeerDataSuppressionStats;
pub use self::gossip::peer_key_for_node;
pub use self::hints::AddressLeakAudit;
pub use self::hints::RebindHintRequest;
pub use self::hints::ScopedHintVault;
pub use self::hints::ScopedRebindHint;
pub use self::hints::audit_wire_bytes_for_plaintext_leak;
pub use self::hints::cluster_id;
pub use self::shell::FederatedDataspaceShell;
pub use self::shell::FederatedShellAction;
pub use self::shell::PeerFacetRevocation;
pub use self::wire_reconcile::WireRangeBound;
pub use self::wire_reconcile::WireRangeBounds;
pub use self::wire_reconcile::WireRangeSummary;
pub use self::wire_reconcile::WireSignedDigest;
