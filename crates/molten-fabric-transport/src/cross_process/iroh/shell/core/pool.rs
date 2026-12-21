//! Persistent multiplexed Iroh peer connection pool (`molten/mesh-pool/2`).
//!
//! Caches live authenticated QUIC connections per peer with bounded peer count, idle timeout, and
//! per-connection stream rotation limits so repeated frames reuse an established QUIC session
//! with zero per-frame handshake overhead. Every frame is acknowledged with a compact 32-byte
//! BLAKE3 digest instead of echoing the full payload.

use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::atomic::AtomicU64;
use std::sync::atomic::Ordering;
use std::time::Duration;

use molten_transport_fabric::transport::MeshRelayPolicy;

use super::*;

/// Dedicated ALPN for persistent multiplexed Aspen mesh connection pooling.
pub const MESH_POOL_ALPN: &[u8] = b"molten/mesh-pool/2";

/// Default maximum cached peer connections in one [`MeshPoolClient`].
pub const DEFAULT_POOL_MAX_PEERS: usize = 64;
/// Default maximum multiplexed streams served over a single pooled connection before clean
/// rotation.
pub const DEFAULT_POOL_MAX_STREAMS_PER_CONN: u64 = 1_024;
/// Default maximum concurrent bidirectional streams per pooled QUIC connection.
pub const DEFAULT_POOL_MAX_CONCURRENT_BIDI: u32 = 64;
/// Default QUIC idle timeout for pooled connections.
pub const DEFAULT_POOL_IDLE_TIMEOUT: Duration = Duration::from_secs(30);
/// Default maximum frame payload size on pooled streams (16 MiB).
pub const DEFAULT_POOL_MAX_FRAME_BYTES: u64 = 16 * 1024 * 1024;

/// Bounded configuration for [`MeshPoolClient`] and [`MeshPoolServer`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MeshPoolConfig {
    pub max_peers: usize,
    pub max_streams_per_connection: u64,
    pub max_concurrent_bidi_streams: u32,
    pub max_frame_bytes: u64,
    pub idle_timeout: Duration,
    pub connect_timeout: Duration,
    pub io_timeout: Duration,
    pub relay_policy: MeshRelayPolicy,
}

impl Default for MeshPoolConfig {
    fn default() -> Self {
        Self {
            max_peers: DEFAULT_POOL_MAX_PEERS,
            max_streams_per_connection: DEFAULT_POOL_MAX_STREAMS_PER_CONN,
            max_concurrent_bidi_streams: DEFAULT_POOL_MAX_CONCURRENT_BIDI,
            max_frame_bytes: DEFAULT_POOL_MAX_FRAME_BYTES,
            idle_timeout: DEFAULT_POOL_IDLE_TIMEOUT,
            connect_timeout: Duration::from_secs(5),
            io_timeout: Duration::from_secs(10),
            relay_policy: MeshRelayPolicy::Disabled,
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
struct PoolCounters {
    pool_hits: AtomicU64,
    pool_misses: AtomicU64,
    handshakes_completed: AtomicU64,
    evictions: AtomicU64,
    reconnects: AtomicU64,
    frames_sent: AtomicU64,
    digest_acks_verified: AtomicU64,
    digest_acks_rejected: AtomicU64,
}

struct CachedPeerConnection {
    connection: iroh::endpoint::Connection,
    streams_used: u64,
    last_touch_seq: u64,
}

/// Authenticated peer target for [`MeshPoolClient`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MeshPeerTarget {
    pub endpoint_id: iroh::EndpointId,
    pub direct_addr: SocketAddr,
    pub relay_urls: Vec<String>,
}

impl MeshPeerTarget {
    fn to_endpoint_addr(&self) -> molten_node_host::error::Result<iroh::EndpointAddr> {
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

/// Persistent multiplexed QUIC client pool over `molten/mesh-pool/2`.
pub struct MeshPoolClient {
    endpoint: iroh::Endpoint,
    local_addr: SocketAddr,
    config: MeshPoolConfig,
    cache: tokio::sync::Mutex<BTreeMap<iroh::EndpointId, CachedPeerConnection>>,
    touch_seq: AtomicU64,
    counters: Arc<PoolCounters>,
}

impl std::fmt::Debug for MeshPoolClient {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("MeshPoolClient")
            .field("local_addr", &self.local_addr)
            .field("relay_policy", &self.config.relay_policy)
            .field("max_peers", &self.config.max_peers)
            .finish()
    }
}

impl MeshPoolClient {
    /// Bind a persistent pooled Iroh endpoint with explicit relay roaming policy and bounded QUIC
    /// limits.
    pub async fn bind(
        bind_addr: SocketAddr,
        capability: EndpointCapability,
        config: MeshPoolConfig,
    ) -> molten_node_host::error::Result<Self> {
        config.validate()?;
        if !capability.permits_client_bind(bind_addr) {
            return Err(molten_node_host::error::Failure::invalid_harness(
                "mesh pool client requires an explicit loopback bind or its admitted unicast bind",
            ));
        }
        let endpoint = bind_pooled_endpoint(bind_addr, capability, &config, false).await?;
        let local_addr = endpoint.bound_sockets().into_iter().next().unwrap_or(bind_addr);
        Ok(Self {
            endpoint,
            local_addr,
            config,
            cache: tokio::sync::Mutex::new(BTreeMap::new()),
            touch_seq: AtomicU64::new(0),
            counters: Arc::new(PoolCounters::default()),
        })
    }

    /// Bound socket address of this pooled client.
    #[must_use]
    pub const fn local_addr(&self) -> SocketAddr {
        self.local_addr
    }

    /// Public endpoint identity (`iroh:<EndpointId>`) of this pooled client.
    #[must_use]
    pub fn endpoint_id(&self) -> iroh::EndpointId {
        self.endpoint.id()
    }

    /// Snapshot of pool reuse, eviction, and digest ACK metrics.
    pub async fn stats(&self) -> MeshPoolStats {
        let cached_connections = self.cache.lock().await.len();
        MeshPoolStats {
            cached_connections,
            pool_hits: self.counters.pool_hits.load(Ordering::Relaxed),
            pool_misses: self.counters.pool_misses.load(Ordering::Relaxed),
            handshakes_completed: self.counters.handshakes_completed.load(Ordering::Relaxed),
            evictions: self.counters.evictions.load(Ordering::Relaxed),
            reconnects: self.counters.reconnects.load(Ordering::Relaxed),
            frames_sent: self.counters.frames_sent.load(Ordering::Relaxed),
            digest_acks_verified: self.counters.digest_acks_verified.load(Ordering::Relaxed),
            digest_acks_rejected: self.counters.digest_acks_rejected.load(Ordering::Relaxed),
        }
    }

    /// Explicitly evict a cached peer connection (for example after a transport error or peer
    /// rotation).
    pub async fn evict_peer(&self, peer_id: &iroh::EndpointId) -> bool {
        let mut cache = self.cache.lock().await;
        if let Some(entry) = cache.remove(peer_id) {
            entry.connection.close(IROH_CLOSE_CODE.into(), b"mesh-pool-evicted");
            self.counters.evictions.fetch_add(1, Ordering::Relaxed);
            true
        } else {
            false
        }
    }

    /// Send one bounded frame over a cached (or freshly dialed) multiplexed QUIC connection and
    /// verify the server's compact 32-byte BLAKE3 digest acknowledgement.
    ///
    /// If a cached connection was closed or reset by the remote peer, it is evicted automatically
    /// and a single fresh connection is dialed before failing.
    pub async fn send_frame_with_digest_ack(
        &self,
        target: &MeshPeerTarget,
        payload: &[u8],
    ) -> molten_node_host::error::Result<[u8; COMPACT_DIGEST_ACK_BYTES]> {
        let payload_len = u64::try_from(payload.len()).map_err(|_| {
            molten_node_host::error::Failure::invalid_harness("mesh pool payload size does not fit u64")
        })?;
        if payload_len == 0 || payload_len > self.config.max_frame_bytes {
            return Err(molten_node_host::error::Failure::invalid_harness(
                "mesh pool outbound frame exceeds admitted frame bound",
            ));
        }

        let (conn, was_reused) = self.acquire_connection(target).await?;
        match self.exchange_on_connection(&conn, payload).await {
            Ok(digest) => Ok(digest),
            Err(_first_err) if was_reused => {
                // Cached connection went stale/closed between check and stream open: evict & reconnect once.
                self.invalidate_if_same(&target.endpoint_id, &conn).await;
                self.counters.reconnects.fetch_add(1, Ordering::Relaxed);
                let (fresh_conn, _reused) = self.acquire_connection(target).await?;
                match self.exchange_on_connection(&fresh_conn, payload).await {
                    Ok(digest) => Ok(digest),
                    Err(second_err) => {
                        self.invalidate_if_same(&target.endpoint_id, &fresh_conn).await;
                        Err(second_err)
                    }
                }
            }
            Err(err) => {
                self.invalidate_if_same(&target.endpoint_id, &conn).await;
                Err(err)
            }
        }
    }

    /// Gracefully close all cached peer connections and the underlying Iroh endpoint.
    pub async fn close(self) {
        let drained: Vec<CachedPeerConnection> = {
            let mut cache = self.cache.lock().await;
            std::mem::take(&mut *cache).into_values().collect()
        };
        for entry in drained {
            entry.connection.close(IROH_CLOSE_CODE.into(), CLIENT_CLOSE_REASON);
        }
        self.endpoint.close().await;
    }

    async fn acquire_connection(
        &self,
        target: &MeshPeerTarget,
    ) -> molten_node_host::error::Result<(iroh::endpoint::Connection, bool)> {
        let mut replaced_stale = false;
        {
            let mut cache = self.cache.lock().await;
            if let Some(entry) = cache.get_mut(&target.endpoint_id) {
                let is_open = entry.connection.close_reason().is_none();
                let under_stream_cap = entry.streams_used < self.config.max_streams_per_connection;
                if is_open && under_stream_cap {
                    entry.streams_used = entry.streams_used.saturating_add(1);
                    entry.last_touch_seq = self.touch_seq.fetch_add(1, Ordering::Relaxed).saturating_add(1);
                    self.counters.pool_hits.fetch_add(1, Ordering::Relaxed);
                    return Ok((entry.connection.clone(), true));
                }
                let stale = cache.remove(&target.endpoint_id);
                if let Some(stale) = stale {
                    stale.connection.close(IROH_CLOSE_CODE.into(), b"mesh-pool-rotated");
                }
                self.counters.evictions.fetch_add(1, Ordering::Relaxed);
                replaced_stale = true;
            }
        }

        let endpoint_addr = target.to_endpoint_addr()?;
        let connection =
            tokio::time::timeout(self.config.connect_timeout, self.endpoint.connect(endpoint_addr, MESH_POOL_ALPN))
                .await
                .map_err(|_| molten_node_host::error::Failure::invalid_harness("mesh pool connect timed out"))?
                .map_err(error)?;

        if connection.remote_id() != target.endpoint_id {
            connection.close(IROH_REFUSED_CLOSE_CODE.into(), UNADMITTED_PEER_CLOSE_REASON);
            return Err(molten_node_host::error::Failure::invalid_harness(
                "mesh pool dial authenticated unexpected remote endpoint identity",
            ));
        }

        self.counters.pool_misses.fetch_add(1, Ordering::Relaxed);
        self.counters.handshakes_completed.fetch_add(1, Ordering::Relaxed);
        if replaced_stale {
            self.counters.reconnects.fetch_add(1, Ordering::Relaxed);
        }

        let seq = self.touch_seq.fetch_add(1, Ordering::Relaxed).saturating_add(1);
        {
            let mut cache = self.cache.lock().await;
            if !cache.contains_key(&target.endpoint_id) {
                while cache.len() >= self.config.max_peers {
                    let oldest_key =
                        cache.iter().min_by_key(|(_, entry)| entry.last_touch_seq).map(|(peer_id, _)| *peer_id);
                    if let Some(evict_id) = oldest_key {
                        if let Some(evicted) = cache.remove(&evict_id) {
                            evicted.connection.close(IROH_CLOSE_CODE.into(), b"mesh-pool-capacity-evict");
                        }
                        self.counters.evictions.fetch_add(1, Ordering::Relaxed);
                    } else {
                        break;
                    }
                }
            }
            if let Some(previous) = cache.insert(target.endpoint_id, CachedPeerConnection {
                connection: connection.clone(),
                streams_used: 1,
                last_touch_seq: seq,
            }) {
                previous.connection.close(IROH_CLOSE_CODE.into(), b"mesh-pool-replaced");
                self.counters.evictions.fetch_add(1, Ordering::Relaxed);
            }
        }

        Ok((connection, false))
    }

    async fn exchange_on_connection(
        &self,
        connection: &iroh::endpoint::Connection,
        payload: &[u8],
    ) -> molten_node_host::error::Result<[u8; COMPACT_DIGEST_ACK_BYTES]> {
        let (mut send, mut receive) = tokio::time::timeout(self.config.io_timeout, connection.open_bi())
            .await
            .map_err(|_| molten_node_host::error::Failure::invalid_harness("mesh pool stream open timed out"))?
            .map_err(error)?;
        write_bounded_frame(&mut send, payload, self.config.max_frame_bytes, self.config.io_timeout).await?;
        let ack_bytes =
            read_bounded_frame(&mut receive, COMPACT_DIGEST_ACK_BYTES as u64, self.config.io_timeout).await?;
        if let Err(err) = verify_compact_digest_ack(payload, &ack_bytes) {
            self.counters.digest_acks_rejected.fetch_add(1, Ordering::Relaxed);
            return Err(err);
        }
        let digest: [u8; COMPACT_DIGEST_ACK_BYTES] = ack_bytes.try_into().map_err(|_| {
            molten_node_host::error::Failure::invalid_harness("mesh pool compact digest ACK size mismatch")
        })?;
        self.counters.frames_sent.fetch_add(1, Ordering::Relaxed);
        self.counters.digest_acks_verified.fetch_add(1, Ordering::Relaxed);
        Ok(digest)
    }

    async fn invalidate_if_same(&self, peer_id: &iroh::EndpointId, broken: &iroh::endpoint::Connection) {
        let mut cache = self.cache.lock().await;
        if let Some(entry) = cache.get(peer_id)
            && entry.connection.stable_id() == broken.stable_id()
            && let Some(removed) = cache.remove(peer_id)
        {
            removed.connection.close(IROH_CLOSE_CODE.into(), b"mesh-pool-broken");
            self.counters.evictions.fetch_add(1, Ordering::Relaxed);
        }
    }
}

/// Persistent multiplexed QUIC server endpoint serving `molten/mesh-pool/2` with compact digest
/// ACKs.
pub struct MeshPoolServer {
    endpoint: iroh::Endpoint,
    local_addr: SocketAddr,
    config: MeshPoolConfig,
    accepted_connections: Arc<AtomicU64>,
    frames_acked: Arc<AtomicU64>,
}

impl std::fmt::Debug for MeshPoolServer {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("MeshPoolServer")
            .field("local_addr", &self.local_addr)
            .field("relay_policy", &self.config.relay_policy)
            .finish()
    }
}

impl MeshPoolServer {
    /// Bind a persistent pooled server endpoint accepting `molten/mesh-pool/2`.
    pub async fn bind(
        bind_addr: SocketAddr,
        capability: EndpointCapability,
        config: MeshPoolConfig,
    ) -> molten_node_host::error::Result<Self> {
        config.validate()?;
        if !capability.permits_listener_bind(bind_addr) {
            return Err(molten_node_host::error::Failure::invalid_harness(
                "mesh pool server requires an explicit loopback bind or its admitted unicast bind",
            ));
        }
        let endpoint = bind_pooled_endpoint(bind_addr, capability, &config, true).await?;
        let local_addr = endpoint.bound_sockets().into_iter().next().unwrap_or(bind_addr);
        Ok(Self {
            endpoint,
            local_addr,
            config,
            accepted_connections: Arc::new(AtomicU64::new(0)),
            frames_acked: Arc::new(AtomicU64::new(0)),
        })
    }

    #[must_use]
    pub const fn local_addr(&self) -> SocketAddr {
        self.local_addr
    }

    #[must_use]
    pub fn endpoint_id(&self) -> iroh::EndpointId {
        self.endpoint.id()
    }

    #[must_use]
    pub fn target(&self) -> MeshPeerTarget {
        MeshPeerTarget {
            endpoint_id: self.endpoint.id(),
            direct_addr: self.local_addr,
            relay_urls: self.config.relay_policy.relay_urls().to_vec(),
        }
    }

    #[must_use]
    pub fn accepted_connections(&self) -> u64 {
        self.accepted_connections.load(Ordering::Relaxed)
    }

    #[must_use]
    pub fn frames_acked(&self) -> u64 {
        self.frames_acked.load(Ordering::Relaxed)
    }

    /// Accept one persistent connection and serve up to `max_frames` multiplexed bidirectional
    /// streams on it, returning compact 32-byte BLAKE3 digest ACKs (never echoing full payloads).
    /// Returns the received frames in arrival order.
    pub async fn serve_one_connection(
        &self,
        expected_client_id: iroh::EndpointId,
        max_frames: usize,
        timeout: Duration,
    ) -> molten_node_host::error::Result<Vec<Vec<u8>>> {
        let incoming = tokio::time::timeout(timeout, self.endpoint.accept())
            .await
            .map_err(|_| molten_node_host::error::Failure::invalid_harness("mesh pool server accept timed out"))?
            .ok_or_else(|| {
                molten_node_host::error::Failure::invalid_harness("mesh pool server closed before accept")
            })?;
        let connection = tokio::time::timeout(timeout, incoming)
            .await
            .map_err(|_| molten_node_host::error::Failure::invalid_harness("mesh pool server handshake timed out"))?
            .map_err(error)?;
        if connection.remote_id() != expected_client_id {
            connection.close(IROH_REFUSED_CLOSE_CODE.into(), UNADMITTED_PEER_CLOSE_REASON);
            return Err(molten_node_host::error::Failure::invalid_harness(
                "mesh pool server refused unadmitted client endpoint",
            ));
        }
        self.accepted_connections.fetch_add(1, Ordering::Relaxed);

        let mut received_frames = Vec::with_capacity(max_frames.min(128));
        for _ in 0..max_frames {
            let (mut send, mut receive) = match tokio::time::timeout(timeout, connection.accept_bi()).await {
                Ok(Ok(pair)) => pair,
                Ok(Err(_closed)) => break,
                Err(_) => break,
            };
            let payload = read_bounded_frame(&mut receive, self.config.max_frame_bytes, self.config.io_timeout).await?;
            let compact_ack = compute_compact_digest_ack(&payload);
            write_bounded_frame(&mut send, &compact_ack, COMPACT_DIGEST_ACK_BYTES as u64, self.config.io_timeout)
                .await?;
            self.frames_acked.fetch_add(1, Ordering::Relaxed);
            received_frames.push(payload);
        }
        // Wait for the client to finish reading the final ACK and close or rotate the connection
        // so dropping `connection` never aborts an in-flight ACK stream.
        let _ = tokio::time::timeout(timeout, connection.closed()).await;
        Ok(received_frames)
    }

    /// Drop/close all active connections by closing this server endpoint gracefully.
    pub async fn close(self) {
        self.endpoint.close().await;
    }
}

async fn bind_pooled_endpoint(
    bind_addr: SocketAddr,
    capability: EndpointCapability,
    config: &MeshPoolConfig,
    is_server: bool,
) -> molten_node_host::error::Result<iroh::Endpoint> {
    let relay_mode = resolve_iroh_relay_mode(&config.relay_policy)?;
    let idle = config.idle_timeout.try_into().map_err(error)?;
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

#[cfg(test)]
mod tests {
    use std::net::IpAddr;
    use std::net::Ipv4Addr;

    use super::*;

    fn test_capability(seed: u8, tag: &str) -> EndpointCapability {
        let cap_ref = format!("blake3:{}", blake3::hash(tag.as_bytes()).to_hex());
        EndpointCapability::from_secret_bytes([seed; IROH_SECRET_KEY_BYTES], cap_ref).expect("test capability")
    }

    #[tokio::test]
    async fn mesh_pool_reuses_live_connection_across_frames_with_compact_digest_ack() {
        let server_cap = test_capability(0x11, "mesh-pool-server");
        let client_cap = test_capability(0x22, "mesh-pool-client");
        let bind_zero = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0);

        let server = MeshPoolServer::bind(bind_zero, server_cap, MeshPoolConfig::default())
            .await
            .expect("bind pool server");
        let client = MeshPoolClient::bind(bind_zero, client_cap, MeshPoolConfig::default())
            .await
            .expect("bind pool client");

        let target = server.target();
        let client_id = client.endpoint_id();
        let frame_count = 6usize;

        let server_task = tokio::spawn(async move {
            let frames = server
                .serve_one_connection(client_id, frame_count, Duration::from_secs(5))
                .await
                .expect("serve pooled connection");
            let conns = server.accepted_connections();
            let acked = server.frames_acked();
            server.close().await;
            (frames, conns, acked)
        });

        let mut expected_payloads = Vec::new();
        for idx in 0..frame_count {
            let payload = format!("pooled-frame-payload-{idx}-{}", "x".repeat(512)).into_bytes();
            let digest = client.send_frame_with_digest_ack(&target, &payload).await.expect("send pooled frame");
            assert_eq!(digest, *blake3::hash(&payload).as_bytes());
            expected_payloads.push(payload);
        }

        let stats = client.stats().await;
        assert_eq!(stats.handshakes_completed, 1, "must perform only 1 QUIC handshake across {frame_count} frames");
        assert_eq!(stats.pool_misses, 1);
        assert_eq!(stats.pool_hits, (frame_count - 1) as u64, "subsequent frames must reuse cached connection");
        assert_eq!(stats.digest_acks_verified, frame_count as u64);
        assert_eq!(stats.digest_acks_rejected, 0);

        client.close().await;
        let (received, accepted_conns, acked) = server_task.await.expect("server join");
        assert_eq!(accepted_conns, 1, "server must accept exactly 1 persistent QUIC connection");
        assert_eq!(acked, frame_count as u64);
        assert_eq!(received, expected_payloads);
    }

    #[tokio::test]
    async fn mesh_pool_evicts_and_reconnects_after_broken_or_rotated_connection() {
        let server_cap = test_capability(0x33, "mesh-pool-reconnect-server");
        let client_cap = test_capability(0x44, "mesh-pool-reconnect-client");
        let bind_zero = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0);

        // Set max_streams_per_connection = 2 to test bounded stream rotation AND explicit eviction.
        let client_cfg = MeshPoolConfig {
            max_streams_per_connection: 2,
            ..MeshPoolConfig::default()
        };
        let server = MeshPoolServer::bind(bind_zero, server_cap, MeshPoolConfig::default())
            .await
            .expect("bind pool server");
        let client = MeshPoolClient::bind(bind_zero, client_cap, client_cfg).await.expect("bind pool client");

        let target = server.target();
        let client_id = client.endpoint_id();

        let server_task = tokio::spawn(async move {
            // Serve 3 separate connections: 2 frames on conn 1 (rotates after cap), 1 frame on conn 2
            // (evicted), 1 frame on conn 3.
            let c1 = server.serve_one_connection(client_id, 2, Duration::from_secs(5)).await.expect("serve conn 1");
            let c2 = server.serve_one_connection(client_id, 1, Duration::from_secs(5)).await.expect("serve conn 2");
            let c3 = server.serve_one_connection(client_id, 1, Duration::from_secs(5)).await.expect("serve conn 3");
            let conns = server.accepted_connections();
            server.close().await;
            (c1, c2, c3, conns)
        });

        // Frames 1 & 2 share connection #1.
        let _ = client.send_frame_with_digest_ack(&target, b"frame-1").await.expect("frame 1");
        let _ = client.send_frame_with_digest_ack(&target, b"frame-2").await.expect("frame 2");
        let stats_mid = client.stats().await;
        assert_eq!(stats_mid.handshakes_completed, 1);
        assert_eq!(stats_mid.pool_hits, 1);

        // Frame 3 hits max_streams_per_connection=2 -> evicts & reconnects cleanly on connection #2.
        let _ = client.send_frame_with_digest_ack(&target, b"frame-3").await.expect("frame 3");
        let stats_rot = client.stats().await;
        assert_eq!(stats_rot.handshakes_completed, 2);
        assert!(stats_rot.evictions >= 1);
        assert!(stats_rot.reconnects >= 1);

        // Explicit eviction simulating broken connection -> frame 4 reconnects cleanly on connection #3.
        assert!(client.evict_peer(&target.endpoint_id).await);
        let _ = client.send_frame_with_digest_ack(&target, b"frame-4").await.expect("frame 4");
        let stats_end = client.stats().await;
        assert_eq!(stats_end.handshakes_completed, 3);
        assert_eq!(stats_end.digest_acks_verified, 4);

        client.close().await;
        let (c1, c2, c3, conns) = server_task.await.expect("server join");
        assert_eq!(conns, 3);
        assert_eq!(c1.len(), 2);
        assert_eq!(c2.len(), 1);
        assert_eq!(c3.len(), 1);
    }

    #[test]
    fn resolve_iroh_relay_mode_admits_https_and_rejects_invalid_policies() {
        assert!(matches!(
            resolve_iroh_relay_mode(&MeshRelayPolicy::Disabled).expect("disabled"),
            iroh::RelayMode::Disabled
        ));

        let valid = MeshRelayPolicy::self_hosted(vec!["https://relay.aspen.example:8443".to_owned()])
            .expect("valid https policy");
        let mode = resolve_iroh_relay_mode(&valid).expect("custom relay mode");
        assert!(matches!(mode, iroh::RelayMode::Custom(_)));

        let unvalidated_http = MeshRelayPolicy::SelfHosted {
            relay_urls: vec!["http://relay.aspen.example".to_owned()],
        };
        assert!(resolve_iroh_relay_mode(&unvalidated_http).is_err(), "http:// must fail closed");

        let unvalidated_empty = MeshRelayPolicy::SelfHosted { relay_urls: Vec::new() };
        assert!(resolve_iroh_relay_mode(&unvalidated_empty).is_err(), "empty relay_urls must fail closed");
    }
}
