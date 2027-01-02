//! Bounded persistent QUIC peer connection cache (`molten/mesh-pool/2`) and transport telemetry
//! counters.

const DEFAULT_POOL_MAX_PEERS: usize = 64;
const DEFAULT_POOL_MAX_STREAMS_PER_CONN: u64 = 1_024;
const DEFAULT_POOL_MAX_CONCURRENT_BIDI: u32 = 64;
const DEFAULT_POOL_MAX_CONCURRENT_UNI: u32 = 128;
const DEFAULT_POOL_IDLE_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(30);

/// Shared transport counters exposed in [`crate::NodeTelemetry`].
#[derive(Debug, Default)]
pub struct TransportCounters {
    pub frames_received: std::sync::atomic::AtomicU64,
    pub frames_rejected: std::sync::atomic::AtomicU64,
    pub frames_dropped: std::sync::atomic::AtomicU64,
    pub frames_unauthenticated: std::sync::atomic::AtomicU64,
    pub pool_hits: std::sync::atomic::AtomicU64,
    pub pool_misses: std::sync::atomic::AtomicU64,
    pub pool_evictions: std::sync::atomic::AtomicU64,
    pub pool_reconnects: std::sync::atomic::AtomicU64,
    pub handshakes_completed: std::sync::atomic::AtomicU64,
    pub digest_acks_verified: std::sync::atomic::AtomicU64,
    pub digest_acks_rejected: std::sync::atomic::AtomicU64,
}

/// Bounded limits for [`PeerConnectionPool`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PeerPoolLimits {
    pub max_peers: usize,
    pub max_streams_per_connection: u64,
    pub max_concurrent_bidi_streams: u32,
    pub max_concurrent_uni_streams: u32,
    pub idle_timeout: std::time::Duration,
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
    pub fn validate(&self) -> Result<(), crate::member::NodeError> {
        if self.max_peers == 0 || self.max_peers > 1_024 {
            return Err(crate::member::NodeError::Config("peer pool max_peers must be within 1..=1024".to_owned()));
        }
        if self.max_streams_per_connection == 0 {
            return Err(crate::member::NodeError::Config(
                "peer pool max_streams_per_connection must be non-zero".to_owned(),
            ));
        }
        if self.max_concurrent_bidi_streams == 0 || self.max_concurrent_bidi_streams > 1_024 {
            return Err(crate::member::NodeError::Config(
                "peer pool max_concurrent_bidi_streams must be within 1..=1024".to_owned(),
            ));
        }
        if self.max_concurrent_uni_streams == 0 || self.max_concurrent_uni_streams > 1_024 {
            return Err(crate::member::NodeError::Config(
                "peer pool max_concurrent_uni_streams must be within 1..=1024".to_owned(),
            ));
        }
        if self.idle_timeout.is_zero() {
            return Err(crate::member::NodeError::Config("peer pool idle_timeout must be non-zero".to_owned()));
        }
        debug_assert!(self.max_peers >= 1 && self.max_peers <= 1_024);
        debug_assert!(!self.idle_timeout.is_zero() && self.max_streams_per_connection > 0);
        Ok(())
    }
}

struct PooledPeerEntry {
    connection: super::driver::QuicConnection,
    streams_used: u64,
    last_touch_seq: u64,
}

/// Bounded persistent QUIC peer connection cache (`molten/mesh-pool/2`).
pub struct PeerConnectionPool {
    limits: PeerPoolLimits,
    cache: tokio::sync::Mutex<std::collections::BTreeMap<iroh_base::PublicKey, PooledPeerEntry>>,
    touch_seq: std::sync::atomic::AtomicU64,
    counters: std::sync::Arc<TransportCounters>,
}

impl PeerConnectionPool {
    /// Create a new validated bounded connection pool backed by `counters`.
    pub fn new(
        limits: PeerPoolLimits,
        counters: std::sync::Arc<TransportCounters>,
    ) -> Result<Self, crate::member::NodeError> {
        limits.validate()?;
        Ok(Self {
            limits,
            cache: tokio::sync::Mutex::new(std::collections::BTreeMap::new()),
            touch_seq: std::sync::atomic::AtomicU64::new(0),
            counters,
        })
    }

    /// Acquire a live cached connection or dial a fresh one over `alpn`, returning `(conn,
    /// was_reused)`.
    pub(super) async fn acquire(
        &self,
        endpoint: &super::driver::QuicEndpoint,
        peer_addr: &super::driver::PeerEndpointAddr,
        alpn: &[u8],
        connect_timeout: std::time::Duration,
    ) -> Result<(super::driver::QuicConnection, bool), crate::member::NodeError> {
        let mut has_replaced_stale = false;
        {
            let mut cache = self.cache.lock().await;
            if let Some(entry) = cache.get_mut(&peer_addr.id) {
                if !entry.connection.is_closed() && entry.streams_used < self.limits.max_streams_per_connection {
                    entry.streams_used = entry.streams_used.saturating_add(1);
                    entry.last_touch_seq =
                        self.touch_seq.fetch_add(1, std::sync::atomic::Ordering::Relaxed).saturating_add(1);
                    self.counters.pool_hits.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    return Ok((entry.connection.clone(), true));
                }
                if let Some(stale) = cache.remove(&peer_addr.id) {
                    stale.connection.close(0, b"mesh-pool-rotated");
                }
                self.counters.pool_evictions.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                has_replaced_stale = true;
            }
        }

        let conn = connect_peer(endpoint, peer_addr, alpn, connect_timeout).await?;
        if conn.remote_id() != Some(peer_addr.id) {
            conn.close(1, b"unauthenticated-peer");
            self.counters.frames_unauthenticated.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            return Err(crate::member::NodeError::Unauthenticated(
                "peer remote_id mismatch during pooled dial".to_owned(),
            ));
        }
        debug_assert_eq!(conn.remote_id(), Some(peer_addr.id));
        debug_assert!(!alpn.is_empty());

        self.counters.pool_misses.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        self.counters.handshakes_completed.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        if has_replaced_stale {
            self.counters.pool_reconnects.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }

        let seq = self.touch_seq.fetch_add(1, std::sync::atomic::Ordering::Relaxed).saturating_add(1);
        {
            let mut cache = self.cache.lock().await;
            if !cache.contains_key(&peer_addr.id) {
                while cache.len() >= self.limits.max_peers {
                    let oldest =
                        cache.iter().min_by_key(|(_, entry)| entry.last_touch_seq).map(|(peer_id, _)| *peer_id);
                    if let Some(evict_id) = oldest {
                        if let Some(evicted) = cache.remove(&evict_id) {
                            evicted.connection.close(0, b"mesh-pool-capacity-evict");
                        }
                        self.counters.pool_evictions.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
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
                previous.connection.close(0, b"mesh-pool-replaced");
                self.counters.pool_evictions.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            }
        }

        Ok((conn, false))
    }

    /// Evict the cached connection for `peer_id` if it matches `broken`.
    pub(super) async fn invalidate_if_same(
        &self,
        peer_id: &iroh_base::PublicKey,
        broken: &super::driver::QuicConnection,
    ) {
        let mut cache = self.cache.lock().await;
        if let Some(entry) = cache.get(peer_id)
            && entry.connection.stable_id() == broken.stable_id()
            && let Some(removed) = cache.remove(peer_id)
        {
            removed.connection.close(0, b"mesh-pool-broken");
            self.counters.pool_evictions.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
    }

    /// Evict a cached peer connection unconditionally.
    pub async fn evict_peer(&self, peer_id: &iroh_base::PublicKey) -> bool {
        let mut cache = self.cache.lock().await;
        if let Some(removed) = cache.remove(peer_id) {
            removed.connection.close(0, b"mesh-pool-evicted");
            self.counters.pool_evictions.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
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
        let mut count = 0_u64;
        for entry in drained {
            entry.connection.close(0, b"mesh-pool-cleared");
            count = count.saturating_add(1);
        }
        if count > 0 {
            self.counters.pool_evictions.fetch_add(count, std::sync::atomic::Ordering::Relaxed);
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

async fn connect_peer(
    endpoint: &super::driver::QuicEndpoint,
    peer_addr: &super::driver::PeerEndpointAddr,
    alpn: &[u8],
    timeout: std::time::Duration,
) -> Result<super::driver::QuicConnection, crate::member::NodeError> {
    tokio::time::timeout(timeout, endpoint.connect(peer_addr, alpn))
        .await
        .map_err(|_| crate::member::NodeError::Timeout("timed out dialing peer".to_owned()))?
}
