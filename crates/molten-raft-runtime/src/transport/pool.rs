//! Bounded persistent QUIC peer connection cache (`molten/mesh-pool/2`) and transport telemetry
//! counters.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::AtomicU64;
use std::sync::atomic::Ordering;
use std::time::Duration;

use crate::node::RuntimeError;

const DEFAULT_POOL_MAX_PEERS: usize = 64;
const DEFAULT_POOL_MAX_STREAMS_PER_CONN: u64 = 1_024;
const DEFAULT_POOL_MAX_CONCURRENT_BIDI: u32 = 64;
const DEFAULT_POOL_MAX_CONCURRENT_UNI: u32 = 128;
const DEFAULT_POOL_IDLE_TIMEOUT: Duration = Duration::from_secs(30);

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
        let mut has_replaced_stale = false;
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
                has_replaced_stale = true;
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
        if has_replaced_stale {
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
        let mut count = 0_u64;
        for entry in drained {
            entry.connection.close(0u8.into(), b"mesh-pool-cleared");
            count = count.saturating_add(1);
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
