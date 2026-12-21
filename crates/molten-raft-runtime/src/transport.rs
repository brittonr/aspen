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

use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::net::Ipv4Addr;
use std::net::Ipv6Addr;
use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::AtomicU64;
use std::sync::atomic::Ordering;
use std::time::Duration;

use serde::Deserialize;
use serde::Serialize;
use tokio::sync::Notify;
use tokio::sync::mpsc;

use crate::node::RuntimeError;
use crate::wire::ClusterKey;
use crate::wire::MAX_FRAME_BYTES;
use crate::wire::RuntimeFrame;
use crate::wire::decode_frame;
use crate::wire::encode_frame;

/// Dedicated ALPN for `molten-raft-runtime` direct QUIC peering.
pub const RAFT_RUNTIME_ALPN: &[u8] = b"molten/raft-runtime/v1";

/// Dedicated ALPN for persistent multiplexed Aspen mesh connection pooling.
pub const MESH_POOL_ALPN: &[u8] = b"molten/mesh-pool/2";

/// Protocol identifier for Aspen self-hosted relay servers.
pub const MESH_RELAY_PROTOCOL_ID: &str = "mesh-relay-v1";

/// Fixed byte length of a compact BLAKE3 digest acknowledgement (32 bytes).
pub const COMPACT_DIGEST_ACK_BYTES: usize = blake3::OUT_LEN;

/// Maximum number of self-hosted relay URLs allowed in one [`MeshRelayPolicy`].
pub const MAX_SELF_HOSTED_RELAY_URLS: usize = 8;

/// Maximum byte length of a single self-hosted relay URL.
pub const MAX_RELAY_URL_BYTES: usize = 256;

const FRAME_PREFIX_BYTES: usize = 8;
const CONNECT_TIMEOUT: Duration = Duration::from_millis(500);
const IO_TIMEOUT: Duration = Duration::from_secs(5);
const SNAPSHOT_IO_TIMEOUT: Duration = Duration::from_secs(30);
const CONTROL_CHANNEL_CAPACITY: usize = 256;
const INGRESS_CHANNEL_CAPACITY: usize = 512;
const DEFAULT_POOL_MAX_PEERS: usize = 64;
const DEFAULT_POOL_MAX_STREAMS_PER_CONN: u64 = 1_024;
const DEFAULT_POOL_MAX_CONCURRENT_BIDI: u32 = 64;
const DEFAULT_POOL_MAX_CONCURRENT_UNI: u32 = 128;
const DEFAULT_POOL_IDLE_TIMEOUT: Duration = Duration::from_secs(30);

/// Explicit, validated relay roaming policy for Aspen mesh Iroh endpoints.
///
/// LAN peers keep direct-QUIC fast-path (`Disabled`), while roaming laptops and leaf peers can
/// traverse NAT/WAN via validated self-hosted `https://` `mesh-relay-v1` URLs while still
/// preferring direct QUIC whenever reachable.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum MeshRelayPolicy {
    /// Disable relay servers completely (direct-QUIC LAN/loopback fast-path only).
    #[default]
    Disabled,
    /// Enable NAT/WAN roaming via explicitly validated self-hosted `https://` relay URLs.
    SelfHosted { relay_urls: Vec<String> },
}

impl MeshRelayPolicy {
    /// Construct a disabled relay policy (direct-QUIC only).
    #[must_use]
    pub const fn disabled() -> Self {
        Self::Disabled
    }

    /// Construct and validate a self-hosted relay policy, failing closed on any invalid URL.
    pub fn self_hosted(relay_urls: Vec<String>) -> Result<Self, RuntimeError> {
        let canonical = validate_relay_url_list(&relay_urls)?;
        Ok(Self::SelfHosted { relay_urls: canonical })
    }

    /// Whether relay roaming is enabled under this policy.
    #[must_use]
    pub const fn is_enabled(&self) -> bool {
        matches!(self, Self::SelfHosted { .. })
    }

    /// Configured canonical relay URLs (empty when disabled).
    #[must_use]
    pub fn relay_urls(&self) -> &[String] {
        match self {
            Self::Disabled => &[],
            Self::SelfHosted { relay_urls } => relay_urls.as_slice(),
        }
    }

    /// Validate this policy and parse its `iroh::RelayUrl` list fail-closed.
    pub fn validate(&self) -> Result<Vec<iroh::RelayUrl>, RuntimeError> {
        match self {
            Self::Disabled => Ok(Vec::new()),
            Self::SelfHosted { relay_urls } => {
                let canonical = validate_relay_url_list(relay_urls)?;
                let mut parsed_urls = Vec::with_capacity(canonical.len());
                for raw in canonical {
                    let parsed: iroh::RelayUrl = raw
                        .parse()
                        .map_err(|err| RuntimeError::Config(format!("invalid iroh relay URL '{raw}': {err}")))?;
                    if parsed.scheme() != "https" {
                        return Err(RuntimeError::Config(format!(
                            "self-hosted relay URL '{raw}' must use https scheme"
                        )));
                    }
                    parsed_urls.push(parsed);
                }
                Ok(parsed_urls)
            }
        }
    }

    /// Resolve this policy into an [`iroh::RelayMode`], failing closed on any invalid URL.
    pub fn to_iroh_relay_mode(&self) -> Result<iroh::RelayMode, RuntimeError> {
        match self {
            Self::Disabled => Ok(iroh::RelayMode::Disabled),
            Self::SelfHosted { .. } => {
                let urls = self.validate()?;
                Ok(iroh::RelayMode::custom(urls))
            }
        }
    }
}

fn validate_relay_url_list(relay_urls: &[String]) -> Result<Vec<String>, RuntimeError> {
    if relay_urls.is_empty() {
        return Err(RuntimeError::Config(
            "self-hosted mesh relay policy requires at least one https:// relay URL".to_owned(),
        ));
    }
    if relay_urls.len() > MAX_SELF_HOSTED_RELAY_URLS {
        return Err(RuntimeError::Config(format!(
            "self-hosted mesh relay policy exceeds maximum of {MAX_SELF_HOSTED_RELAY_URLS} URLs"
        )));
    }
    let mut normalized = Vec::with_capacity(relay_urls.len());
    let mut seen = BTreeSet::new();
    for raw in relay_urls {
        let canonical = validate_self_hosted_relay_url(raw)?;
        if !seen.insert(canonical.clone()) {
            return Err(RuntimeError::Config(format!("duplicate self-hosted relay URL: {canonical}")));
        }
        normalized.push(canonical);
    }
    Ok(normalized)
}

/// Strictly validate a single self-hosted `https://` relay URL fail-closed.
pub fn validate_self_hosted_relay_url(raw: &str) -> Result<String, RuntimeError> {
    if raw.is_empty() {
        return Err(RuntimeError::Config("mesh relay URL must not be empty".to_owned()));
    }
    if raw.len() > MAX_RELAY_URL_BYTES {
        return Err(RuntimeError::Config(format!(
            "mesh relay URL exceeds maximum length of {MAX_RELAY_URL_BYTES} bytes"
        )));
    }
    if raw.bytes().any(|b| b.is_ascii_control() || b.is_ascii_whitespace() || !b.is_ascii()) {
        return Err(RuntimeError::Config(
            "mesh relay URL must contain only printable non-whitespace ASCII characters".to_owned(),
        ));
    }
    let Some(rest) = raw.strip_prefix("https://") else {
        return Err(RuntimeError::Config("mesh relay URL must start with strict https://".to_owned()));
    };
    if rest.contains('?') || rest.contains('#') || rest.contains('\\') {
        return Err(RuntimeError::Config(
            "mesh relay URL must not contain query strings, fragments, or backslashes".to_owned(),
        ));
    }
    let (authority, path) = match rest.find('/') {
        Some(idx) => {
            let Some(auth) = rest.get(..idx) else {
                return Err(RuntimeError::Config("malformed mesh relay authority".to_owned()));
            };
            let Some(tail) = rest.get(idx..) else {
                return Err(RuntimeError::Config("malformed mesh relay path".to_owned()));
            };
            (auth, tail)
        }
        None => (rest, ""),
    };
    if authority.is_empty() {
        return Err(RuntimeError::Config("mesh relay URL must specify a host".to_owned()));
    }
    if authority.contains('@') {
        return Err(RuntimeError::Config("mesh relay URL must not embed userinfo credentials".to_owned()));
    }
    let canonical_authority = validate_and_canonicalize_relay_authority(authority)?;
    let lower_path = path.to_ascii_lowercase();
    if path.contains("..") || lower_path.contains("%2e") || lower_path.contains("%2f") || lower_path.contains("%5c") {
        return Err(RuntimeError::Config(
            "mesh relay URL path must not contain traversal or encoded path separators".to_owned(),
        ));
    }
    let trimmed_path = path.trim_end_matches('/');
    if trimmed_path.is_empty() {
        Ok(format!("https://{canonical_authority}"))
    } else {
        Ok(format!("https://{canonical_authority}{trimmed_path}"))
    }
}

fn validate_and_canonicalize_relay_authority(authority: &str) -> Result<String, RuntimeError> {
    if let Some(bracketed) = authority.strip_prefix('[') {
        let Some(close_idx) = bracketed.find(']') else {
            return Err(RuntimeError::Config("unclosed IPv6 literal in mesh relay URL".to_owned()));
        };
        let Some(ipv6_text) = bracketed.get(..close_idx) else {
            return Err(RuntimeError::Config("invalid IPv6 literal slice in mesh relay URL".to_owned()));
        };
        let addr: Ipv6Addr = ipv6_text
            .parse()
            .map_err(|_| RuntimeError::Config("malformed IPv6 host in mesh relay URL".to_owned()))?;
        let Some(after) = bracketed.get(close_idx.saturating_add(1)..) else {
            return Err(RuntimeError::Config("malformed IPv6 port suffix in mesh relay URL".to_owned()));
        };
        if !after.is_empty() {
            let Some(port_text) = after.strip_prefix(':') else {
                return Err(RuntimeError::Config("unexpected suffix after IPv6 host in mesh relay URL".to_owned()));
            };
            validate_relay_port(port_text)?;
            return Ok(format!("[{addr}]:{port_text}"));
        }
        return Ok(format!("[{addr}]"));
    }

    let (host, port) = match authority.rsplit_once(':') {
        Some((h, p)) => (h, Some(p)),
        None => (authority, None),
    };
    if host.is_empty() || host.contains(':') {
        return Err(RuntimeError::Config("malformed host in mesh relay URL".to_owned()));
    }
    let trimmed = host.strip_suffix('.').unwrap_or(host);
    if trimmed.is_empty() || trimmed.starts_with('.') {
        return Err(RuntimeError::Config("mesh relay URL host must not be empty".to_owned()));
    }
    let mut last_label = "";
    for label in trimmed.split('.') {
        if label.is_empty() || label.len() > 63 {
            return Err(RuntimeError::Config("mesh relay URL contains an empty or overlong DNS label".to_owned()));
        }
        if label.starts_with('-') || label.ends_with('-') {
            return Err(RuntimeError::Config("mesh relay URL DNS label must not start or end with '-'".to_owned()));
        }
        if !label.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') {
            return Err(RuntimeError::Config("mesh relay URL host contains invalid characters".to_owned()));
        }
        last_label = label;
    }
    // RFC 1123 / WHATWG host rule: an all-numeric final label must be a valid dotted IPv4 address.
    if last_label.bytes().all(|b| b.is_ascii_digit()) {
        let _addr: Ipv4Addr = trimmed
            .parse()
            .map_err(|_| RuntimeError::Config("malformed numeric IPv4 host in mesh relay URL".to_owned()))?;
    }
    let lower_host = host.to_ascii_lowercase();
    if let Some(port_text) = port {
        validate_relay_port(port_text)?;
        Ok(format!("{lower_host}:{port_text}"))
    } else {
        Ok(lower_host)
    }
}

fn validate_relay_port(port_text: &str) -> Result<(), RuntimeError> {
    if port_text.is_empty() || !port_text.bytes().all(|b| b.is_ascii_digit()) {
        return Err(RuntimeError::Config("mesh relay URL port must be numeric".to_owned()));
    }
    let port: u16 = port_text
        .parse()
        .map_err(|_| RuntimeError::Config("mesh relay URL port out of u16 range".to_owned()))?;
    if port == 0 {
        return Err(RuntimeError::Config("mesh relay URL port must be non-zero".to_owned()));
    }
    Ok(())
}

/// Compute the 32-byte compact BLAKE3 digest acknowledgement for an encoded frame.
#[must_use]
pub fn compute_compact_digest_ack(payload: &[u8]) -> [u8; COMPACT_DIGEST_ACK_BYTES] {
    *blake3::hash(payload).as_bytes()
}

/// Verify a compact 32-byte BLAKE3 digest acknowledgement in constant time.
pub fn verify_compact_digest_ack(payload: &[u8], ack: &[u8]) -> Result<(), RuntimeError> {
    let ack_bytes: [u8; COMPACT_DIGEST_ACK_BYTES] = ack.try_into().map_err(|_| {
        RuntimeError::Transport(format!(
            "compact digest ACK length mismatch: expected {COMPACT_DIGEST_ACK_BYTES}, got {}",
            ack.len()
        ))
    })?;
    let expected = blake3::hash(payload);
    if expected != blake3::Hash::from_bytes(ack_bytes) {
        return Err(RuntimeError::Transport("compact digest ACK mismatch".to_owned()));
    }
    Ok(())
}

/// Bounded limits for [`PeerConnectionPool`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PeerPoolLimits {
    pub max_peers: usize,
    pub max_streams_per_connection: u64,
    pub max_concurrent_bidi_streams: u32,
    pub max_concurrent_uni_streams: u32,
    pub idle_timeout: Duration,
}

impl Default for PeerPoolLimits {
    fn default() -> Self {
        Self {
            max_peers: DEFAULT_POOL_MAX_PEERS,
            max_streams_per_connection: DEFAULT_POOL_MAX_STREAMS_PER_CONN,
            max_concurrent_bidi_streams: DEFAULT_POOL_MAX_CONCURRENT_BIDI,
            max_concurrent_uni_streams: DEFAULT_POOL_MAX_CONCURRENT_UNI,
            idle_timeout: DEFAULT_POOL_IDLE_TIMEOUT,
        }
    }
}

impl PeerPoolLimits {
    /// Validate all pool and QUIC stream bounds fail-closed.
    pub fn validate(&self) -> Result<(), RuntimeError> {
        if self.max_peers == 0 || self.max_peers > 1_024 {
            return Err(RuntimeError::Config("peer pool max_peers must be within 1..=1024".to_owned()));
        }
        if self.max_streams_per_connection == 0 {
            return Err(RuntimeError::Config("peer pool max_streams_per_connection must be non-zero".to_owned()));
        }
        if self.max_concurrent_bidi_streams == 0 || self.max_concurrent_bidi_streams > 1_024 {
            return Err(RuntimeError::Config(
                "peer pool max_concurrent_bidi_streams must be within 1..=1024".to_owned(),
            ));
        }
        if self.max_concurrent_uni_streams == 0 || self.max_concurrent_uni_streams > 1_024 {
            return Err(RuntimeError::Config(
                "peer pool max_concurrent_uni_streams must be within 1..=1024".to_owned(),
            ));
        }
        if self.idle_timeout.is_zero() {
            return Err(RuntimeError::Config("peer pool idle_timeout must be non-zero".to_owned()));
        }
        Ok(())
    }
}

struct PooledPeerEntry {
    connection: iroh::endpoint::Connection,
    streams_used: u64,
    last_touch_seq: u64,
}

/// Bounded persistent QUIC peer connection cache (`molten/mesh-pool/2`).
pub struct PeerConnectionPool {
    limits: PeerPoolLimits,
    cache: tokio::sync::Mutex<BTreeMap<iroh::EndpointId, PooledPeerEntry>>,
    touch_seq: AtomicU64,
    counters: Arc<TransportCounters>,
}

impl PeerConnectionPool {
    /// Create a new validated bounded connection pool backed by `counters`.
    pub fn new(limits: PeerPoolLimits, counters: Arc<TransportCounters>) -> Result<Self, RuntimeError> {
        limits.validate()?;
        Ok(Self {
            limits,
            cache: tokio::sync::Mutex::new(BTreeMap::new()),
            touch_seq: AtomicU64::new(0),
            counters,
        })
    }

    /// Acquire a live cached connection or dial a fresh one over `alpn`, returning `(conn,
    /// was_reused)`.
    pub async fn acquire(
        &self,
        endpoint: &iroh::Endpoint,
        peer_addr: &iroh::EndpointAddr,
        alpn: &[u8],
        connect_timeout: Duration,
    ) -> Result<(iroh::endpoint::Connection, bool), RuntimeError> {
        let mut replaced_stale = false;
        {
            let mut cache = self.cache.lock().await;
            if let Some(entry) = cache.get_mut(&peer_addr.id) {
                if entry.connection.close_reason().is_none()
                    && entry.streams_used < self.limits.max_streams_per_connection
                {
                    entry.streams_used = entry.streams_used.saturating_add(1);
                    entry.last_touch_seq = self.touch_seq.fetch_add(1, Ordering::Relaxed).saturating_add(1);
                    self.counters.pool_hits.fetch_add(1, Ordering::Relaxed);
                    return Ok((entry.connection.clone(), true));
                }
                if let Some(stale) = cache.remove(&peer_addr.id) {
                    stale.connection.close(0u8.into(), b"mesh-pool-rotated");
                }
                self.counters.pool_evictions.fetch_add(1, Ordering::Relaxed);
                replaced_stale = true;
            }
        }

        let conn = connect_peer(endpoint, peer_addr, alpn, connect_timeout).await?;
        if conn.remote_id() != peer_addr.id {
            conn.close(1u8.into(), b"unauthenticated-peer");
            self.counters.frames_unauthenticated.fetch_add(1, Ordering::Relaxed);
            return Err(RuntimeError::Unauthenticated("peer remote_id mismatch during pooled dial".to_owned()));
        }

        self.counters.pool_misses.fetch_add(1, Ordering::Relaxed);
        self.counters.handshakes_completed.fetch_add(1, Ordering::Relaxed);
        if replaced_stale {
            self.counters.pool_reconnects.fetch_add(1, Ordering::Relaxed);
        }

        let seq = self.touch_seq.fetch_add(1, Ordering::Relaxed).saturating_add(1);
        {
            let mut cache = self.cache.lock().await;
            if !cache.contains_key(&peer_addr.id) {
                while cache.len() >= self.limits.max_peers {
                    let oldest =
                        cache.iter().min_by_key(|(_, entry)| entry.last_touch_seq).map(|(peer_id, _)| *peer_id);
                    if let Some(evict_id) = oldest {
                        if let Some(evicted) = cache.remove(&evict_id) {
                            evicted.connection.close(0u8.into(), b"mesh-pool-capacity-evict");
                        }
                        self.counters.pool_evictions.fetch_add(1, Ordering::Relaxed);
                    } else {
                        break;
                    }
                }
            }
            if let Some(previous) = cache.insert(peer_addr.id, PooledPeerEntry {
                connection: conn.clone(),
                streams_used: 1,
                last_touch_seq: seq,
            }) {
                previous.connection.close(0u8.into(), b"mesh-pool-replaced");
                self.counters.pool_evictions.fetch_add(1, Ordering::Relaxed);
            }
        }

        Ok((conn, false))
    }

    /// Evict the cached connection for `peer_id` if it matches `broken`.
    pub async fn invalidate_if_same(&self, peer_id: &iroh::EndpointId, broken: &iroh::endpoint::Connection) {
        let mut cache = self.cache.lock().await;
        if let Some(entry) = cache.get(peer_id)
            && entry.connection.stable_id() == broken.stable_id()
            && let Some(removed) = cache.remove(peer_id)
        {
            removed.connection.close(0u8.into(), b"mesh-pool-broken");
            self.counters.pool_evictions.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// Evict a cached peer connection unconditionally.
    pub async fn evict_peer(&self, peer_id: &iroh::EndpointId) -> bool {
        let mut cache = self.cache.lock().await;
        if let Some(removed) = cache.remove(peer_id) {
            removed.connection.close(0u8.into(), b"mesh-pool-evicted");
            self.counters.pool_evictions.fetch_add(1, Ordering::Relaxed);
            true
        } else {
            false
        }
    }

    /// Evict all cached connections (e.g. during network isolation or shutdown).
    pub async fn clear(&self) {
        let drained: Vec<PooledPeerEntry> = {
            let mut cache = self.cache.lock().await;
            std::mem::take(&mut *cache).into_values().collect()
        };
        let count = u64::try_from(drained.len()).unwrap_or(u64::MAX);
        for entry in drained {
            entry.connection.close(0u8.into(), b"mesh-pool-cleared");
        }
        if count > 0 {
            self.counters.pool_evictions.fetch_add(count, Ordering::Relaxed);
        }
    }

    /// Number of currently cached peer connections.
    pub async fn len(&self) -> usize {
        self.cache.lock().await.len()
    }

    /// Whether the connection pool has zero cached entries.
    pub async fn is_empty(&self) -> bool {
        self.cache.lock().await.is_empty()
    }
}

/// Latest-wins slot for outbound `InstallSnapshot` frames to one peer.
#[derive(Default)]
struct LatestSnapshotSlot {
    pending: std::sync::Mutex<Option<Vec<u8>>>,
    notify: Notify,
}

impl LatestSnapshotSlot {
    fn replace(&self, frame: Vec<u8>) {
        if let Ok(mut guard) = self.pending.lock() {
            *guard = Some(frame);
        }
        self.notify.notify_one();
    }

    fn take(&self) -> Option<Vec<u8>> {
        self.pending.lock().ok().and_then(|mut guard| guard.take())
    }
}

struct PeerHandle {
    endpoint_addr: iroh::EndpointAddr,
    control_tx: mpsc::Sender<Vec<u8>>,
    snapshot_slot: Arc<LatestSnapshotSlot>,
}

/// Shared transport counters exposed in [`crate::RaftTelemetry`].
#[derive(Debug, Default)]
pub struct TransportCounters {
    pub frames_received: AtomicU64,
    pub frames_rejected: AtomicU64,
    pub frames_dropped: AtomicU64,
    pub frames_unauthenticated: AtomicU64,
    pub pool_hits: AtomicU64,
    pub pool_misses: AtomicU64,
    pub pool_evictions: AtomicU64,
    pub pool_reconnects: AtomicU64,
    pub handshakes_completed: AtomicU64,
    pub digest_acks_verified: AtomicU64,
    pub digest_acks_rejected: AtomicU64,
}

/// Live Iroh QUIC transport for one Raft voter.
pub struct IrohRaftTransport {
    endpoint: iroh::Endpoint,
    local_addr: SocketAddr,
    key: ClusterKey,
    relay_policy: MeshRelayPolicy,
    pool: Arc<PeerConnectionPool>,
    peers: BTreeMap<String, PeerHandle>,
    counters: Arc<TransportCounters>,
    isolated: Arc<AtomicBool>,
    shutdown: Arc<AtomicBool>,
}

impl std::fmt::Debug for IrohRaftTransport {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("IrohRaftTransport")
            .field("local_addr", &self.local_addr)
            .field("relay_policy", &self.relay_policy)
            .field("peer_count", &self.peers.len())
            .finish()
    }
}

/// Explicit bind configuration for [`IrohRaftTransport::bind_with_relay_policy`].
#[derive(Clone, Debug)]
pub struct RaftTransportBindConfig<'a> {
    pub node_id: &'a str,
    pub bind_addr: SocketAddr,
    pub peer_addrs: &'a BTreeMap<String, SocketAddr>,
    pub key: ClusterKey,
    pub relay_policy: &'a MeshRelayPolicy,
    pub pool_limits: PeerPoolLimits,
    pub isolated: Arc<AtomicBool>,
    pub shutdown: Arc<AtomicBool>,
}

impl IrohRaftTransport {
    /// Bind the local Iroh QUIC endpoint with direct-QUIC fast-path (`MeshRelayPolicy::Disabled`)
    /// and spawn ingress + per-peer pooled egress tasks.
    pub async fn bind(
        node_id: &str,
        bind_addr: SocketAddr,
        peer_addrs: &BTreeMap<String, SocketAddr>,
        key: ClusterKey,
        isolated: Arc<AtomicBool>,
        shutdown: Arc<AtomicBool>,
    ) -> Result<(Self, mpsc::Receiver<RuntimeFrame>), RuntimeError> {
        Self::bind_with_relay_policy(RaftTransportBindConfig {
            node_id,
            bind_addr,
            peer_addrs,
            key,
            relay_policy: &MeshRelayPolicy::Disabled,
            pool_limits: PeerPoolLimits::default(),
            isolated,
            shutdown,
        })
        .await
    }

    /// Bind the local Iroh QUIC endpoint with an explicit validated [`MeshRelayPolicy`] and
    /// bounded [`PeerPoolLimits`].
    pub async fn bind_with_relay_policy(
        config: RaftTransportBindConfig<'_>,
    ) -> Result<(Self, mpsc::Receiver<RuntimeFrame>), RuntimeError> {
        let RaftTransportBindConfig {
            node_id,
            bind_addr,
            peer_addrs,
            key,
            relay_policy,
            pool_limits,
            isolated,
            shutdown,
        } = config;
        pool_limits.validate()?;
        let validated_relays = relay_policy.validate()?;
        let relay_mode = relay_policy.to_iroh_relay_mode()?;
        let idle = pool_limits
            .idle_timeout
            .try_into()
            .map_err(|err| RuntimeError::Config(format!("invalid pool idle timeout: {err}")))?;
        let transport_cfg = iroh::endpoint::QuicTransportConfig::builder()
            .max_concurrent_bidi_streams(pool_limits.max_concurrent_bidi_streams.into())
            .max_concurrent_uni_streams(pool_limits.max_concurrent_uni_streams.into())
            .max_idle_timeout(Some(idle))
            .build();

        let secret_key = key.derive_iroh_secret_key(node_id);
        let endpoint = iroh::Endpoint::builder(iroh::endpoint::presets::Minimal)
            .relay_mode(relay_mode)
            .portmapper_config(iroh::endpoint::PortmapperConfig::Disabled)
            .clear_ip_transports()
            .bind_addr(bind_addr)
            .map_err(|error| RuntimeError::Transport(format!("configure iroh bind_addr: {error}")))?
            .secret_key(secret_key)
            .transport_config(transport_cfg)
            .alpns(vec![MESH_POOL_ALPN.to_vec(), RAFT_RUNTIME_ALPN.to_vec()])
            .bind()
            .await
            .map_err(|error| RuntimeError::Transport(format!("bind iroh endpoint: {error}")))?;

        let local_addr = endpoint.bound_sockets().into_iter().next().unwrap_or(bind_addr);

        let counters = Arc::new(TransportCounters::default());
        let pool = Arc::new(PeerConnectionPool::new(pool_limits, Arc::clone(&counters))?);
        let mut allowed_senders: BTreeMap<iroh::EndpointId, String> = BTreeMap::new();
        let mut peers = BTreeMap::new();

        for (peer_id, peer_socket) in peer_addrs {
            if peer_id == node_id {
                continue;
            }
            let remote_id = key.derive_iroh_endpoint_id(peer_id);
            allowed_senders.insert(remote_id, peer_id.clone());

            let (control_tx, control_rx) = mpsc::channel::<Vec<u8>>(CONTROL_CHANNEL_CAPACITY);
            let snapshot_slot = Arc::new(LatestSnapshotSlot::default());

            let mut transport_addrs = Vec::with_capacity(validated_relays.len().saturating_add(1));
            transport_addrs.push(iroh::TransportAddr::Ip(*peer_socket));
            for relay_url in &validated_relays {
                transport_addrs.push(iroh::TransportAddr::Relay(relay_url.clone()));
            }
            let peer_addr = iroh::EndpointAddr::from_parts(remote_id, transport_addrs);

            spawn_control_sender(
                endpoint.clone(),
                Arc::clone(&pool),
                peer_addr.clone(),
                control_rx,
                Arc::clone(&isolated),
                Arc::clone(&shutdown),
            );
            spawn_snapshot_sender(
                endpoint.clone(),
                Arc::clone(&pool),
                peer_addr.clone(),
                Arc::clone(&snapshot_slot),
                Arc::clone(&isolated),
                Arc::clone(&shutdown),
            );

            peers.insert(peer_id.clone(), PeerHandle {
                endpoint_addr: peer_addr,
                control_tx,
                snapshot_slot,
            });
        }

        let (ingress_tx, ingress_rx) = mpsc::channel::<RuntimeFrame>(INGRESS_CHANNEL_CAPACITY);
        spawn_ingress_loop(IngressLoopConfig {
            endpoint: endpoint.clone(),
            local_node_id: node_id.to_owned(),
            key: key.clone(),
            allowed_senders: Arc::new(allowed_senders),
            ingress_tx,
            counters: Arc::clone(&counters),
            isolated: Arc::clone(&isolated),
            shutdown: Arc::clone(&shutdown),
        });

        Ok((
            Self {
                endpoint,
                local_addr,
                key,
                relay_policy: relay_policy.clone(),
                pool,
                peers,
                counters,
                isolated,
                shutdown,
            },
            ingress_rx,
        ))
    }

    /// Actual bound UDP socket address (useful when `bind_addr` used port `0`).
    #[must_use]
    pub const fn local_addr(&self) -> SocketAddr {
        self.local_addr
    }

    /// Configured relay roaming policy for this transport.
    #[must_use]
    pub const fn relay_policy(&self) -> &MeshRelayPolicy {
        &self.relay_policy
    }

    /// Shared transport telemetry counters (including pool hits/misses/evictions/digest ACKs).
    #[must_use]
    pub fn counters(&self) -> &Arc<TransportCounters> {
        &self.counters
    }

    /// Persistent peer connection pool backing outbound streams.
    #[must_use]
    pub fn connection_pool(&self) -> &Arc<PeerConnectionPool> {
        &self.pool
    }

    /// Enqueue an outbound frame to `frame.envelope.to` without blocking the Raft step loop.
    pub fn send(&self, frame: &RuntimeFrame) {
        if self.isolated.load(Ordering::Acquire) || self.shutdown.load(Ordering::Acquire) {
            return;
        }
        let Some(peer) = self.peers.get(&frame.envelope.to) else {
            return;
        };
        let Ok(encoded) = encode_frame(&self.key, frame) else {
            self.counters.frames_dropped.fetch_add(1, Ordering::Relaxed);
            return;
        };
        if frame.is_snapshot() {
            peer.snapshot_slot.replace(encoded);
        } else if peer.control_tx.try_send(encoded).is_err() {
            self.counters.frames_dropped.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// Send one authenticated frame over the persistent `molten/mesh-pool/2` bidirectional stream
    /// and verify the peer's compact 32-byte BLAKE3 digest acknowledgement (never echoing the full
    /// payload). Automatically evicts and reconnects once if a cached connection broke.
    pub async fn send_frame_with_digest_ack(
        &self,
        frame: &RuntimeFrame,
        timeout: Duration,
    ) -> Result<[u8; COMPACT_DIGEST_ACK_BYTES], RuntimeError> {
        if self.isolated.load(Ordering::Acquire) {
            return Err(RuntimeError::Transport("transport is isolated".to_owned()));
        }
        if self.shutdown.load(Ordering::Acquire) {
            return Err(RuntimeError::ShuttingDown);
        }
        let Some(peer) = self.peers.get(&frame.envelope.to) else {
            return Err(RuntimeError::Transport(format!("unknown peer '{}'", frame.envelope.to)));
        };
        let encoded = encode_frame(&self.key, frame)?;
        let (conn, was_reused) =
            self.pool.acquire(&self.endpoint, &peer.endpoint_addr, MESH_POOL_ALPN, CONNECT_TIMEOUT).await?;

        match send_bi_with_digest_ack(&conn, &encoded, timeout, &self.counters).await {
            Ok(digest) => Ok(digest),
            Err(_first_err) if was_reused => {
                self.pool.invalidate_if_same(&peer.endpoint_addr.id, &conn).await;
                self.counters.pool_reconnects.fetch_add(1, Ordering::Relaxed);
                let (fresh, _reused) =
                    self.pool.acquire(&self.endpoint, &peer.endpoint_addr, MESH_POOL_ALPN, CONNECT_TIMEOUT).await?;
                match send_bi_with_digest_ack(&fresh, &encoded, timeout, &self.counters).await {
                    Ok(digest) => Ok(digest),
                    Err(second_err) => {
                        self.pool.invalidate_if_same(&peer.endpoint_addr.id, &fresh).await;
                        Err(second_err)
                    }
                }
            }
            Err(err) => {
                self.pool.invalidate_if_same(&peer.endpoint_addr.id, &conn).await;
                Err(err)
            }
        }
    }

    /// Gracefully close all pooled connections and the underlying Iroh QUIC endpoint.
    pub async fn close(self) {
        self.shutdown.store(true, Ordering::Release);
        for peer in self.peers.values() {
            peer.snapshot_slot.notify.notify_waiters();
        }
        self.pool.clear().await;
        self.endpoint.close().await;
    }
}

fn spawn_control_sender(
    endpoint: iroh::Endpoint,
    pool: Arc<PeerConnectionPool>,
    peer_addr: iroh::EndpointAddr,
    mut rx: mpsc::Receiver<Vec<u8>>,
    isolated: Arc<AtomicBool>,
    shutdown: Arc<AtomicBool>,
) {
    tokio::spawn(async move {
        while let Some(bytes) = rx.recv().await {
            if shutdown.load(Ordering::Acquire) {
                break;
            }
            if isolated.load(Ordering::Acquire) {
                let _ = pool.evict_peer(&peer_addr.id).await;
                continue;
            }
            if send_one_pooled_frame(&endpoint, &pool, &peer_addr, &bytes, IO_TIMEOUT).await.is_err() {
                // Drain stale queued control frames so recovery immediately sends the freshest Raft state.
                while rx.try_recv().is_ok() {}
            }
        }
    });
}

fn spawn_snapshot_sender(
    endpoint: iroh::Endpoint,
    pool: Arc<PeerConnectionPool>,
    peer_addr: iroh::EndpointAddr,
    slot: Arc<LatestSnapshotSlot>,
    isolated: Arc<AtomicBool>,
    shutdown: Arc<AtomicBool>,
) {
    tokio::spawn(async move {
        while !shutdown.load(Ordering::Acquire) {
            if let Some(bytes) = slot.take() {
                if isolated.load(Ordering::Acquire) {
                    let _ = pool.evict_peer(&peer_addr.id).await;
                    continue;
                }
                let _ = send_one_pooled_frame(&endpoint, &pool, &peer_addr, &bytes, SNAPSHOT_IO_TIMEOUT).await;
            } else {
                slot.notify.notified().await;
            }
        }
    });
}

async fn send_one_pooled_frame(
    endpoint: &iroh::Endpoint,
    pool: &PeerConnectionPool,
    peer_addr: &iroh::EndpointAddr,
    bytes: &[u8],
    timeout: Duration,
) -> Result<(), ()> {
    let (conn, was_reused) =
        pool.acquire(endpoint, peer_addr, MESH_POOL_ALPN, CONNECT_TIMEOUT).await.map_err(|_| ())?;

    match write_uni_frame(&conn, bytes, timeout).await {
        Ok(()) => Ok(()),
        Err(()) if was_reused => {
            pool.invalidate_if_same(&peer_addr.id, &conn).await;
            let (fresh, _) =
                pool.acquire(endpoint, peer_addr, MESH_POOL_ALPN, CONNECT_TIMEOUT).await.map_err(|_| ())?;
            if write_uni_frame(&fresh, bytes, timeout).await.is_err() {
                pool.invalidate_if_same(&peer_addr.id, &fresh).await;
                return Err(());
            }
            Ok(())
        }
        Err(()) => {
            pool.invalidate_if_same(&peer_addr.id, &conn).await;
            Err(())
        }
    }
}

async fn write_uni_frame(conn: &iroh::endpoint::Connection, bytes: &[u8], timeout: Duration) -> Result<(), ()> {
    let mut send = tokio::time::timeout(timeout, conn.open_uni()).await.map_err(|_| ())?.map_err(|_| ())?;
    write_framed(&mut send, bytes, timeout).await
}

async fn send_bi_with_digest_ack(
    conn: &iroh::endpoint::Connection,
    bytes: &[u8],
    timeout: Duration,
    counters: &TransportCounters,
) -> Result<[u8; COMPACT_DIGEST_ACK_BYTES], RuntimeError> {
    let (mut send, mut recv) = tokio::time::timeout(timeout, conn.open_bi())
        .await
        .map_err(|_| RuntimeError::Timeout("timed out opening pooled bidirectional stream".to_owned()))?
        .map_err(|err| RuntimeError::Transport(format!("open pooled bi stream: {err}")))?;
    write_framed(&mut send, bytes, timeout)
        .await
        .map_err(|()| RuntimeError::Transport("failed writing pooled frame".to_owned()))?;
    let ack = read_framed_bounded(&mut recv, COMPACT_DIGEST_ACK_BYTES, timeout)
        .await
        .map_err(|()| RuntimeError::Transport("failed reading compact digest ACK".to_owned()))?;
    if let Err(err) = verify_compact_digest_ack(bytes, &ack) {
        counters.digest_acks_rejected.fetch_add(1, Ordering::Relaxed);
        return Err(err);
    }
    let digest: [u8; COMPACT_DIGEST_ACK_BYTES] = ack
        .try_into()
        .map_err(|_| RuntimeError::Transport("compact digest ACK length mismatch".to_owned()))?;
    counters.digest_acks_verified.fetch_add(1, Ordering::Relaxed);
    Ok(digest)
}

async fn connect_peer(
    endpoint: &iroh::Endpoint,
    peer_addr: &iroh::EndpointAddr,
    alpn: &[u8],
    timeout: Duration,
) -> Result<iroh::endpoint::Connection, RuntimeError> {
    tokio::time::timeout(timeout, endpoint.connect(peer_addr.clone(), alpn))
        .await
        .map_err(|_| RuntimeError::Timeout("timed out dialing peer".to_owned()))?
        .map_err(|err| RuntimeError::Transport(format!("dial peer failed: {err}")))
}

async fn write_framed(send: &mut iroh::endpoint::SendStream, payload: &[u8], timeout: Duration) -> Result<(), ()> {
    let len = u64::try_from(payload.len()).map_err(|_| ())?;
    let prefix = len.to_be_bytes();
    tokio::time::timeout(timeout, send.write_all(&prefix)).await.map_err(|_| ())?.map_err(|_| ())?;
    tokio::time::timeout(timeout, send.write_all(payload)).await.map_err(|_| ())?.map_err(|_| ())?;
    send.finish().map_err(|_| ())
}

struct IngressLoopConfig {
    endpoint: iroh::Endpoint,
    local_node_id: String,
    key: ClusterKey,
    allowed_senders: Arc<BTreeMap<iroh::EndpointId, String>>,
    ingress_tx: mpsc::Sender<RuntimeFrame>,
    counters: Arc<TransportCounters>,
    isolated: Arc<AtomicBool>,
    shutdown: Arc<AtomicBool>,
}

fn spawn_ingress_loop(config: IngressLoopConfig) {
    let IngressLoopConfig {
        endpoint,
        local_node_id,
        key,
        allowed_senders,
        ingress_tx,
        counters,
        isolated,
        shutdown,
    } = config;
    tokio::spawn(async move {
        while let Some(incoming) = endpoint.accept().await {
            if shutdown.load(Ordering::Acquire) {
                break;
            }
            let local_node_id = local_node_id.clone();
            let key = key.clone();
            let allowed_senders = Arc::clone(&allowed_senders);
            let ingress_tx = ingress_tx.clone();
            let counters = Arc::clone(&counters);
            let isolated = Arc::clone(&isolated);
            let shutdown = Arc::clone(&shutdown);

            tokio::spawn(async move {
                let Ok(conn) = tokio::time::timeout(IO_TIMEOUT, incoming).await else {
                    return;
                };
                let Ok(conn) = conn else {
                    return;
                };
                let remote_id = conn.remote_id();
                let Some(expected_peer_id) = allowed_senders.get(&remote_id).cloned() else {
                    counters.frames_unauthenticated.fetch_add(1, Ordering::Relaxed);
                    return;
                };

                // Spawn bidirectional stream handler for pooled compact-digest-ACK exchanges
                // alongside unidirectional Raft consensus streams on the same QUIC connection.
                let bi_conn = conn.clone();
                let bi_local = local_node_id.clone();
                let bi_expected = expected_peer_id.clone();
                let bi_key = key.clone();
                let bi_tx = ingress_tx.clone();
                let bi_counters = Arc::clone(&counters);
                let bi_isolated = Arc::clone(&isolated);
                let bi_shutdown = Arc::clone(&shutdown);
                tokio::spawn(async move {
                    while !bi_shutdown.load(Ordering::Acquire) {
                        let Ok((mut send, mut recv)) = bi_conn.accept_bi().await else {
                            break;
                        };
                        if bi_isolated.load(Ordering::Acquire) {
                            continue;
                        }
                        let Ok(raw) = read_framed(&mut recv, SNAPSHOT_IO_TIMEOUT).await else {
                            bi_counters.frames_rejected.fetch_add(1, Ordering::Relaxed);
                            continue;
                        };
                        if handle_inbound_raw_frame(&bi_key, &bi_expected, &bi_local, &raw, &bi_tx, &bi_counters) {
                            let compact_ack = compute_compact_digest_ack(&raw);
                            let _ = write_framed(&mut send, &compact_ack, IO_TIMEOUT).await;
                        }
                    }
                });

                while !shutdown.load(Ordering::Acquire) {
                    let Ok(mut recv) = conn.accept_uni().await else {
                        break;
                    };
                    if isolated.load(Ordering::Acquire) {
                        continue;
                    }
                    let Ok(raw) = read_framed(&mut recv, SNAPSHOT_IO_TIMEOUT).await else {
                        counters.frames_rejected.fetch_add(1, Ordering::Relaxed);
                        continue;
                    };
                    let _ =
                        handle_inbound_raw_frame(&key, &expected_peer_id, &local_node_id, &raw, &ingress_tx, &counters);
                }
            });
        }
    });
}

fn handle_inbound_raw_frame(
    key: &ClusterKey,
    expected_peer_id: &str,
    local_node_id: &str,
    raw: &[u8],
    ingress_tx: &mpsc::Sender<RuntimeFrame>,
    counters: &TransportCounters,
) -> bool {
    match decode_frame(key, raw) {
        Ok(frame) => {
            if frame.envelope.from != expected_peer_id || frame.envelope.to != local_node_id {
                counters.frames_unauthenticated.fetch_add(1, Ordering::Relaxed);
                return false;
            }
            counters.frames_received.fetch_add(1, Ordering::Relaxed);
            if ingress_tx.try_send(frame).is_err() {
                counters.frames_dropped.fetch_add(1, Ordering::Relaxed);
                return false;
            }
            true
        }
        Err(RuntimeError::Unauthenticated(_)) => {
            counters.frames_unauthenticated.fetch_add(1, Ordering::Relaxed);
            false
        }
        Err(_) => {
            counters.frames_rejected.fetch_add(1, Ordering::Relaxed);
            false
        }
    }
}

async fn read_framed(recv: &mut iroh::endpoint::RecvStream, timeout: Duration) -> Result<Vec<u8>, ()> {
    read_framed_bounded(recv, MAX_FRAME_BYTES, timeout).await
}

async fn read_framed_bounded(
    recv: &mut iroh::endpoint::RecvStream,
    max_bytes: usize,
    timeout: Duration,
) -> Result<Vec<u8>, ()> {
    let mut prefix = [0_u8; FRAME_PREFIX_BYTES];
    tokio::time::timeout(timeout, recv.read_exact(&mut prefix)).await.map_err(|_| ())?.map_err(|_| ())?;
    let payload_len_u64 = u64::from_be_bytes(prefix);
    let max_u64 = u64::try_from(max_bytes).map_err(|_| ())?;
    if payload_len_u64 == 0 || payload_len_u64 > max_u64 {
        return Err(());
    }
    let payload_len = usize::try_from(payload_len_u64).map_err(|_| ())?;
    let mut buf = vec![0_u8; payload_len];
    tokio::time::timeout(timeout, recv.read_exact(&mut buf)).await.map_err(|_| ())?.map_err(|_| ())?;
    Ok(buf)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::net::IpAddr;
    use std::net::Ipv4Addr;
    use std::net::SocketAddr;
    use std::net::UdpSocket;
    use std::sync::Arc;
    use std::sync::atomic::AtomicBool;
    use std::sync::atomic::Ordering;
    use std::time::Duration;

    use molten_raft_core::model::Message;
    use molten_raft_core::model::ReplicaMessageEnvelope;

    use super::*;

    fn free_udp_addr() -> Result<SocketAddr, String> {
        let sock = UdpSocket::bind(SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0)).map_err(|e| e.to_string())?;
        sock.local_addr().map_err(|e| e.to_string())
    }

    fn sample_frame(from: &str, to: &str, term: u64) -> RuntimeFrame {
        RuntimeFrame {
            envelope: ReplicaMessageEnvelope {
                group_binding_ref: crate::identity::labeled_ref("group", "pool-test"),
                service_generation: 1,
                from: from.to_owned(),
                to: to.to_owned(),
                message: Message::TimeoutNow {
                    term,
                    leader_id: from.to_owned(),
                    config_epoch: 1,
                    fencing_epoch: 1,
                },
            },
            command_payloads: BTreeMap::new(),
            snapshot_bytes: None,
            sender_seeded: true,
            bootstrap_seed: false,
            genesis_seed: None,
        }
    }

    #[test]
    fn mesh_relay_policy_rejects_invalid_and_admits_https_urls() -> Result<(), String> {
        assert!(!MeshRelayPolicy::disabled().is_enabled());
        assert!(matches!(
            MeshRelayPolicy::disabled().to_iroh_relay_mode().map_err(|e| e.to_string())?,
            iroh::RelayMode::Disabled
        ));

        let admitted = MeshRelayPolicy::self_hosted(vec![
            "https://relay.aspen.internal/".to_owned(),
            "https://relay2.aspen.internal:8443/mesh-relay-v1".to_owned(),
        ])
        .map_err(|e| e.to_string())?;
        assert!(admitted.is_enabled());
        assert_eq!(admitted.relay_urls().len(), 2);
        assert!(matches!(admitted.to_iroh_relay_mode().map_err(|e| e.to_string())?, iroh::RelayMode::Custom(_)));

        assert!(MeshRelayPolicy::self_hosted(Vec::new()).is_err());
        for bad in [
            "",
            "http://relay.aspen.internal",
            "HTTPS://relay.aspen.internal",
            "ws://relay.aspen.internal",
            "https://",
            "https://user:pass@relay.aspen.internal",
            "https://relay.aspen.internal?k=v",
            "https://relay.aspen.internal#frag",
            "https://relay.aspen.internal:0",
            "https://relay.aspen.internal/../escape",
            "https://relay.aspen.internal/%2e%2e/escape",
            "https://relay.aspen.internal/%2Fescape",
            "https://999.999.999.999",
            "https://127.0.0.256:8443",
            "https://bad host.internal",
        ] {
            assert!(
                MeshRelayPolicy::self_hosted(vec![bad.to_owned()]).is_err(),
                "expected {bad:?} to be rejected fail-closed"
            );
        }

        // Case-insensitive hostnames canonicalize to lowercase and reject duplicates fail-closed.
        assert!(
            MeshRelayPolicy::self_hosted(vec![
                "https://Relay.Aspen.Internal/".to_owned(),
                "https://relay.aspen.internal".to_owned(),
            ])
            .is_err(),
            "case-insensitive duplicate relay URLs must fail closed"
        );

        // Direct struct bypass must still fail closed in `to_iroh_relay_mode`.
        let forged = MeshRelayPolicy::SelfHosted {
            relay_urls: vec!["http://insecure.aspen.internal".to_owned()],
        };
        assert!(forged.to_iroh_relay_mode().is_err());

        // Zero or out-of-range PeerPoolLimits must fail closed in validate() and PeerConnectionPool::new().
        let counters = Arc::new(TransportCounters::default());
        for bad_limits in [
            PeerPoolLimits {
                max_peers: 0,
                ..PeerPoolLimits::default()
            },
            PeerPoolLimits {
                max_streams_per_connection: 0,
                ..PeerPoolLimits::default()
            },
            PeerPoolLimits {
                max_concurrent_bidi_streams: 0,
                ..PeerPoolLimits::default()
            },
            PeerPoolLimits {
                max_concurrent_uni_streams: 0,
                ..PeerPoolLimits::default()
            },
            PeerPoolLimits {
                idle_timeout: Duration::ZERO,
                ..PeerPoolLimits::default()
            },
        ] {
            assert!(bad_limits.validate().is_err(), "expected {bad_limits:?} to fail closed");
            assert!(
                PeerConnectionPool::new(bad_limits, Arc::clone(&counters)).is_err(),
                "expected PeerConnectionPool::new({bad_limits:?}) to fail closed"
            );
        }

        // Compact digest ACK verification checks constant-time BLAKE3 match.
        let payload = b"raft-frame-payload";
        let ack = compute_compact_digest_ack(payload);
        verify_compact_digest_ack(payload, &ack).map_err(|e| e.to_string())?;
        let mut tampered = ack;
        if let Some(first) = tampered.first_mut() {
            *first ^= 0xFF;
        }
        assert!(verify_compact_digest_ack(payload, &tampered).is_err());
        assert!(verify_compact_digest_ack(payload, &ack[..16]).is_err());
        Ok(())
    }

    #[tokio::test]
    async fn pooled_raft_transport_reuses_connections_evicts_broken_and_verifies_digest_ack() -> Result<(), String> {
        let key = ClusterKey::from_secret(&[0x55_u8; 32]).map_err(|e| e.to_string())?;
        let addr_a = free_udp_addr()?;
        let addr_b = free_udp_addr()?;
        let mut peers = BTreeMap::new();
        peers.insert("node-a".to_owned(), addr_a);
        peers.insert("node-b".to_owned(), addr_b);

        // Zero pool limits must be rejected fail-closed before binding any socket.
        let zero_limits = PeerPoolLimits {
            max_peers: 0,
            ..PeerPoolLimits::default()
        };
        assert!(
            IrohRaftTransport::bind_with_relay_policy(RaftTransportBindConfig {
                node_id: "node-a",
                bind_addr: addr_a,
                peer_addrs: &peers,
                key: key.clone(),
                relay_policy: &MeshRelayPolicy::Disabled,
                pool_limits: zero_limits,
                isolated: Arc::new(AtomicBool::new(false)),
                shutdown: Arc::new(AtomicBool::new(false)),
            })
            .await
            .is_err(),
            "zero max_peers must fail closed at bind_with_relay_policy"
        );

        let (tx_a, _rx_a) = IrohRaftTransport::bind_with_relay_policy(RaftTransportBindConfig {
            node_id: "node-a",
            bind_addr: addr_a,
            peer_addrs: &peers,
            key: key.clone(),
            relay_policy: &MeshRelayPolicy::Disabled,
            pool_limits: PeerPoolLimits::default(),
            isolated: Arc::new(AtomicBool::new(false)),
            shutdown: Arc::new(AtomicBool::new(false)),
        })
        .await
        .map_err(|e| e.to_string())?;

        let (tx_b, mut rx_b) = IrohRaftTransport::bind_with_relay_policy(RaftTransportBindConfig {
            node_id: "node-b",
            bind_addr: addr_b,
            peer_addrs: &peers,
            key: key.clone(),
            relay_policy: &MeshRelayPolicy::Disabled,
            pool_limits: PeerPoolLimits::default(),
            isolated: Arc::new(AtomicBool::new(false)),
            shutdown: Arc::new(AtomicBool::new(false)),
        })
        .await
        .map_err(|e| e.to_string())?;

        // Send 5 frames over the pooled bi-stream path; expect 1 QUIC handshake + 4 pool hits!
        for term in 1..=5_u64 {
            let frame = sample_frame("node-a", "node-b", term);
            let encoded = encode_frame(&key, &frame).map_err(|e| e.to_string())?;
            let ack =
                tx_a.send_frame_with_digest_ack(&frame, Duration::from_secs(5)).await.map_err(|e| e.to_string())?;
            assert_eq!(ack, compute_compact_digest_ack(&encoded));
            let received = tokio::time::timeout(Duration::from_secs(5), rx_b.recv())
                .await
                .map_err(|_| "timed out waiting for ingress frame".to_owned())?
                .ok_or_else(|| "ingress channel closed".to_owned())?;
            assert_eq!(received.envelope.from, "node-a");
        }

        assert_eq!(tx_a.counters().handshakes_completed.load(Ordering::Relaxed), 1);
        assert_eq!(tx_a.counters().pool_hits.load(Ordering::Relaxed), 4);
        assert_eq!(tx_a.counters().digest_acks_verified.load(Ordering::Relaxed), 5);

        // Simulate broken/evicted connection -> next frame cleanly reconnects.
        let peer_b_id = key.derive_iroh_endpoint_id("node-b");
        assert!(tx_a.connection_pool().evict_peer(&peer_b_id).await);
        let frame6 = sample_frame("node-a", "node-b", 6);
        let _ack6 =
            tx_a.send_frame_with_digest_ack(&frame6, Duration::from_secs(5)).await.map_err(|e| e.to_string())?;
        assert_eq!(tx_a.counters().handshakes_completed.load(Ordering::Relaxed), 2);
        assert!(tx_a.counters().pool_evictions.load(Ordering::Relaxed) >= 1);
        assert_eq!(tx_a.counters().digest_acks_verified.load(Ordering::Relaxed), 6);

        tx_a.close().await;
        tx_b.close().await;
        Ok(())
    }
}
