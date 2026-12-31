//! Mutual-authenticated Iroh QUIC peer transport for `molten-raft-runtime`.
//!
//! Each voter binds a single Iroh endpoint with a deterministic Ed25519 identity derived from
//! `(ClusterKey, node_id)` and an explicit, validated [`MeshRelayPolicy`] (`Disabled` for
//! direct-QUIC LAN fast-path, or `SelfHosted { relay_urls }` for roaming NAT/WAN traversal via
//! self-hosted `mesh-relay-v1`).
//!
//! Outbound traffic reuses a persistent multiplexed connection pool (`molten/mesh-pool/2`) with
//! bounded peer count, idle timeout, and per-connection stream rotation limits, eliminating
//! per-frame QUIC handshakes while keeping separate control and snapshot send lanes so large
//! `InstallSnapshot` payloads never head-of-line-block heartbeats or elections.

mod endpoint;
mod framing;
mod io;
mod lanes;
mod listen;
mod proxy;

#[path = "network/quic"]
mod driver {
    #[cfg(feature = "iroh-relay")]
    mod irohbackend;
    #[cfg(all(feature = "no-reqwest", not(feature = "iroh-relay")))]
    mod noq_backend;

    pub(super) struct BindEndpointRequest<'a> {
        pub(super) node_id: &'a str,
        pub(super) bind_addr: std::net::SocketAddr,
        pub(super) peer_addrs: &'a std::collections::BTreeMap<String, std::net::SocketAddr>,
        pub(super) key: &'a crate::protocol::ClusterKey,
        pub(super) relay_policy: &'a super::MeshRelayPolicy,
        pub(super) pool_limits: super::PeerPoolLimits,
    }

    #[cfg(feature = "iroh-relay")]
    pub(super) use irohbackend::*;
    #[cfg(all(feature = "no-reqwest", not(feature = "iroh-relay")))]
    pub(super) use noq_backend::BoundQuicSetup;
    #[cfg(all(feature = "no-reqwest", not(feature = "iroh-relay")))]
    pub(super) use noq_backend::PeerEndpointAddr;
    #[cfg(all(feature = "no-reqwest", not(feature = "iroh-relay")))]
    pub(super) use noq_backend::QuicConnection;
    #[cfg(all(feature = "no-reqwest", not(feature = "iroh-relay")))]
    pub(super) use noq_backend::QuicEndpoint;
    #[cfg(all(feature = "no-reqwest", not(feature = "iroh-relay")))]
    pub(super) use noq_backend::QuicIncoming;
    #[cfg(all(feature = "no-reqwest", not(feature = "iroh-relay")))]
    pub(super) use noq_backend::QuicRecvStream;
    #[cfg(all(feature = "no-reqwest", not(feature = "iroh-relay")))]
    pub(super) use noq_backend::QuicSendStream;

    #[cfg(all(feature = "no-reqwest", not(feature = "iroh-relay")))]
    pub(super) async fn bind_endpoint(
        req: BindEndpointRequest<'_>,
    ) -> Result<BoundQuicSetup, crate::member::NodeError> {
        noq_backend::bind_endpoint(
            req.node_id,
            req.bind_addr,
            req.peer_addrs,
            req.key,
            req.relay_policy,
            req.pool_limits,
        )
        .await
    }

    impl QuicIncoming {
        pub(in crate::network) async fn accept(self) -> Result<QuicConnection, crate::member::NodeError> {
            let conn = self
                .inner
                .await
                .map_err(|err| crate::member::NodeError::Transport(format!("accept incoming peer: {err}")))?;
            #[cfg(all(feature = "no-reqwest", not(feature = "iroh-relay")))]
            noq_backend::verify_post_quantum_handshake(&conn)?;
            Ok(QuicConnection { inner: conn })
        }
    }
}

#[cfg(test)]
mod tests;

mod constants {
    /// Dedicated ALPN for `molten-raft-runtime` direct QUIC peering.
    pub const RAFT_RUNTIME_ALPN: &[u8] = b"molten/raft-runtime/v1";

    /// Dedicated ALPN for persistent multiplexed Aspen mesh connection pooling.
    pub const MESH_POOL_ALPN: &[u8] = b"molten/mesh-pool/2";

    /// Protocol identifier for Aspen self-hosted relay servers.
    pub const MESH_RELAY_PROTOCOL_ID: &str = "mesh-relay-v1";

    /// Fixed byte length of a compact BLAKE3 digest acknowledgement (32 bytes).
    pub const COMPACT_DIGEST_ACK_BYTES: usize = blake3::OUT_LEN;

    /// Maximum number of self-hosted relay URLs allowed in one [`super::MeshRelayPolicy`].
    pub const MAX_SELF_HOSTED_RELAY_URLS: usize = 8;

    /// Maximum byte length of a single self-hosted relay URL.
    pub const MAX_RELAY_URL_BYTES: usize = 256;
}

pub use self::constants::*;

const CONNECT_TIMEOUT: std::time::Duration = std::time::Duration::from_millis(500);
const IO_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(5);
const SNAPSHOT_IO_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(30);
const CONTROL_CHANNEL_CAPACITY: usize = 256;
const INGRESS_CHANNEL_CAPACITY: usize = 512;

pub use endpoint::IrohPeerTransport;
pub use framing::compute_compact_digest_ack;
pub use framing::verify_compact_digest_ack;
pub use lanes::PeerConnectionPool;
pub use lanes::PeerPoolLimits;
pub use lanes::TransportCounters;
pub use listen::PeerTransportBindConfig;
pub use proxy::MeshRelayPolicy;
pub use proxy::validate_self_hosted_relay_url;
