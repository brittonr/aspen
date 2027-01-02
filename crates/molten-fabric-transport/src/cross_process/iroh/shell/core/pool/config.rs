use super::super::*;

/// Dedicated ALPN for persistent multiplexed Aspen mesh connection pooling.
pub const MESH_POOL_ALPN: &[u8] = b"molten/mesh-pool/2";

/// Default maximum cached peer connections in one [`super::MeshPoolClient`].
pub const DEFAULT_POOL_MAX_PEERS: usize = 64;
/// Default maximum multiplexed streams served over a single pooled connection before clean
/// rotation.
pub const DEFAULT_POOL_MAX_STREAMS_PER_CONN: u64 = 1_024;
/// Default maximum concurrent bidirectional streams per pooled QUIC connection.
pub const DEFAULT_POOL_MAX_CONCURRENT_BIDI: u32 = 64;
/// Default QUIC idle timeout for pooled connections.
pub const DEFAULT_POOL_IDLE_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(30);
/// Default maximum frame payload size on pooled streams (16 MiB).
pub const DEFAULT_POOL_MAX_FRAME_BYTES: u64 = 16 * 1024 * 1024;

/// Bounded configuration for [`super::MeshPoolClient`] and [`super::MeshPoolServer`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MeshPoolConfig {
    pub max_peers: usize,
    pub max_streams_per_connection: u64,
    pub max_concurrent_bidi_streams: u32,
    pub max_frame_bytes: u64,
    pub idle_timeout: std::time::Duration,
    pub connect_timeout: std::time::Duration,
    pub io_timeout: std::time::Duration,
    pub relay_policy: molten_transport_fabric::transport::MeshRelayPolicy,
}

impl Default for MeshPoolConfig {
    fn default() -> Self {
        Self {
            max_peers: DEFAULT_POOL_MAX_PEERS,
            max_streams_per_connection: DEFAULT_POOL_MAX_STREAMS_PER_CONN,
            max_concurrent_bidi_streams: DEFAULT_POOL_MAX_CONCURRENT_BIDI,
            max_frame_bytes: DEFAULT_POOL_MAX_FRAME_BYTES,
            idle_timeout: DEFAULT_POOL_IDLE_TIMEOUT,
            connect_timeout: std::time::Duration::from_secs(5),
            io_timeout: std::time::Duration::from_secs(10),
            relay_policy: molten_transport_fabric::transport::MeshRelayPolicy::Disabled,
        }
    }
}

impl MeshPoolConfig {
    /// Validate all pool bounds and relay roaming policy fail-closed.
    pub fn validate(&self) -> molten_node_host::error::Result<()> {
        if self.max_peers == 0 || self.max_peers > 1_024 {
            return Err(molten_node_host::error::Failure::invalid_harness(
                "mesh pool max_peers must be within 1..=1024",
            ));
        }
        if self.max_streams_per_connection == 0 {
            return Err(molten_node_host::error::Failure::invalid_harness(
                "mesh pool max_streams_per_connection must be non-zero",
            ));
        }
        if self.max_concurrent_bidi_streams == 0 || self.max_concurrent_bidi_streams > 1_024 {
            return Err(molten_node_host::error::Failure::invalid_harness(
                "mesh pool max_concurrent_bidi_streams must be within 1..=1024",
            ));
        }
        if self.max_frame_bytes == 0 || self.max_frame_bytes > 80 * 1024 * 1024 {
            return Err(molten_node_host::error::Failure::invalid_harness(
                "mesh pool max_frame_bytes must be within 1..=80MiB",
            ));
        }
        if self.idle_timeout.is_zero() || self.connect_timeout.is_zero() || self.io_timeout.is_zero() {
            return Err(molten_node_host::error::Failure::invalid_harness("mesh pool timeouts must be non-zero"));
        }
        let _validated_relays = self.relay_policy.validate()?;
        debug_assert!(self.max_peers > 0);
        debug_assert!(self.max_frame_bytes > 0);
        Ok(())
    }
}

/// Snapshot of connection-pool reuse, eviction, and compact digest ACK counters.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MeshPoolStats {
    pub cached_connections: usize,
    pub pool_hits: u64,
    pub pool_misses: u64,
    pub handshakes_completed: u64,
    pub evictions: u64,
    pub reconnects: u64,
    pub frames_sent: u64,
    pub digest_acks_verified: u64,
    pub digest_acks_rejected: u64,
}

#[derive(Default)]
pub(super) struct PoolCounters {
    pub(super) pool_hits: std::sync::atomic::AtomicU64,
    pub(super) pool_misses: std::sync::atomic::AtomicU64,
    pub(super) handshakes_completed: std::sync::atomic::AtomicU64,
    pub(super) evictions: std::sync::atomic::AtomicU64,
    pub(super) reconnects: std::sync::atomic::AtomicU64,
    pub(super) frames_sent: std::sync::atomic::AtomicU64,
    pub(super) digest_acks_verified: std::sync::atomic::AtomicU64,
    pub(super) digest_acks_rejected: std::sync::atomic::AtomicU64,
}

pub(super) struct CachedPeerConnection {
    pub(super) connection: iroh::endpoint::Connection,
    pub(super) streams_used: u64,
    pub(super) last_touch_seq: u64,
}

/// Authenticated peer target for [`super::MeshPoolClient`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MeshPeerTarget {
    pub endpoint_id: iroh::EndpointId,
    pub direct_addr: std::net::SocketAddr,
    pub relay_urls: Vec<String>,
}

impl MeshPeerTarget {
    pub(super) fn to_endpoint_addr(&self) -> molten_node_host::error::Result<iroh::EndpointAddr> {
        let mut addrs = Vec::with_capacity(self.relay_urls.len().saturating_add(1));
        addrs.push(iroh::TransportAddr::Ip(self.direct_addr));
        for raw in &self.relay_urls {
            let normalized = molten_transport_fabric::transport::validate_self_hosted_relay_url(raw)?;
            let parsed: iroh::RelayUrl = normalized.parse().map_err(error)?;
            addrs.push(iroh::TransportAddr::Relay(parsed));
        }
        Ok(iroh::EndpointAddr::from_parts(self.endpoint_id, addrs))
    }
}

pub(super) async fn bind_pooled_endpoint(
    bind_addr: std::net::SocketAddr,
    capability: EndpointCapability,
    config: &MeshPoolConfig,
    is_server: bool,
) -> molten_node_host::error::Result<iroh::Endpoint> {
    let relay_mode = resolve_iroh_relay_mode(&config.relay_policy)?;
    let idle = config.idle_timeout.try_into().map_err(error)?;
    debug_assert!(config.max_concurrent_bidi_streams > 0);
    debug_assert!(!config.idle_timeout.is_zero());
    let transport_cfg = iroh::endpoint::QuicTransportConfig::builder()
        .max_concurrent_bidi_streams(config.max_concurrent_bidi_streams.into())
        .max_concurrent_uni_streams(config.max_concurrent_bidi_streams.into())
        .max_idle_timeout(Some(idle))
        .build();
    let mut builder = iroh::Endpoint::builder(iroh::endpoint::presets::Minimal)
        .relay_mode(relay_mode)
        .portmapper_config(iroh::endpoint::PortmapperConfig::Disabled)
        .clear_ip_transports()
        .bind_addr(bind_addr)
        .map_err(error)?
        .secret_key(capability.secret_key)
        .transport_config(transport_cfg);
    if is_server {
        builder = builder.alpns(vec![MESH_POOL_ALPN.to_vec()]);
    }
    builder.bind().await.map_err(error)
}
