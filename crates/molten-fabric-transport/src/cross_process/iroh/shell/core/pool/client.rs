use super::super::*;

/// Persistent multiplexed QUIC client pool over `molten/mesh-pool/2`.
pub struct MeshPoolClient {
    endpoint: iroh::Endpoint,
    local_addr: std::net::SocketAddr,
    config: super::options::MeshPoolConfig,
    cache: tokio::sync::Mutex<std::collections::BTreeMap<iroh::EndpointId, super::options::CachedPeerConnection>>,
    touch_seq: std::sync::atomic::AtomicU64,
    counters: std::sync::Arc<super::options::PoolCounters>,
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
        bind_addr: std::net::SocketAddr,
        capability: EndpointCapability,
        config: super::options::MeshPoolConfig,
    ) -> molten_node_host::error::Result<Self> {
        config.validate()?;
        if !capability.permits_client_bind(bind_addr) {
            return Err(molten_node_host::error::Failure::invalid_harness(
                "mesh pool client requires an explicit loopback bind or its admitted unicast bind",
            ));
        }
        let endpoint = super::options::bind_pooled_endpoint(bind_addr, capability, &config, false).await?;
        let local_addr = endpoint.bound_sockets().into_iter().next().unwrap_or(bind_addr);
        Ok(Self {
            endpoint,
            local_addr,
            config,
            cache: tokio::sync::Mutex::new(std::collections::BTreeMap::new()),
            touch_seq: std::sync::atomic::AtomicU64::new(0),
            counters: std::sync::Arc::new(super::options::PoolCounters::default()),
        })
    }

    /// Bound socket address of this pooled client.
    #[must_use]
    pub const fn local_addr(&self) -> std::net::SocketAddr {
        self.local_addr
    }

    /// Public endpoint identity (`iroh:<EndpointId>`) of this pooled client.
    #[must_use]
    pub fn endpoint_id(&self) -> iroh::EndpointId {
        self.endpoint.id()
    }

    /// Snapshot of pool reuse, eviction, and digest ACK metrics.
    pub async fn stats(&self) -> super::options::MeshPoolStats {
        let cached_connections = self.cache.lock().await.len();
        super::options::MeshPoolStats {
            cached_connections,
            pool_hits: self.counters.pool_hits.load(std::sync::atomic::Ordering::Relaxed),
            pool_misses: self.counters.pool_misses.load(std::sync::atomic::Ordering::Relaxed),
            handshakes_completed: self.counters.handshakes_completed.load(std::sync::atomic::Ordering::Relaxed),
            evictions: self.counters.evictions.load(std::sync::atomic::Ordering::Relaxed),
            reconnects: self.counters.reconnects.load(std::sync::atomic::Ordering::Relaxed),
            frames_sent: self.counters.frames_sent.load(std::sync::atomic::Ordering::Relaxed),
            digest_acks_verified: self.counters.digest_acks_verified.load(std::sync::atomic::Ordering::Relaxed),
            digest_acks_rejected: self.counters.digest_acks_rejected.load(std::sync::atomic::Ordering::Relaxed),
        }
    }

    /// Explicitly evict a cached peer connection (for example after a transport error or peer
    /// rotation).
    pub async fn evict_peer(&self, peer_id: &iroh::EndpointId) -> bool {
        let mut cache = self.cache.lock().await;
        if let Some(entry) = cache.remove(peer_id) {
            entry.connection.close(IROH_CLOSE_CODE.into(), b"mesh-pool-evicted");
            self.counters.evictions.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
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
        target: &super::options::MeshPeerTarget,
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
        debug_assert!(payload_len > 0);
        debug_assert!(payload_len <= self.config.max_frame_bytes);

        let (conn, was_reused) = self.acquire_connection(target).await?;
        match self.exchange_on_connection(&conn, payload).await {
            Ok(digest) => Ok(digest),
            Err(_first_err) if was_reused => {
                // Cached connection went stale/closed between check and stream open: evict & reconnect once.
                self.invalidate_if_same(&target.endpoint_id, &conn).await;
                self.counters.reconnects.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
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
        let drained: Vec<super::options::CachedPeerConnection> = {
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
        target: &super::options::MeshPeerTarget,
    ) -> molten_node_host::error::Result<(iroh::endpoint::Connection, bool)> {
        let mut was_replaced_stale = false;
        {
            let mut cache = self.cache.lock().await;
            if let Some(entry) = cache.get_mut(&target.endpoint_id) {
                let is_open = entry.connection.close_reason().is_none();
                let is_under_stream_cap = entry.streams_used < self.config.max_streams_per_connection;
                if is_open && is_under_stream_cap {
                    entry.streams_used = entry.streams_used.saturating_add(1);
                    entry.last_touch_seq =
                        self.touch_seq.fetch_add(1, std::sync::atomic::Ordering::Relaxed).saturating_add(1);
                    self.counters.pool_hits.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    return Ok((entry.connection.clone(), true));
                }
                let stale = cache.remove(&target.endpoint_id);
                if let Some(stale) = stale {
                    stale.connection.close(IROH_CLOSE_CODE.into(), b"mesh-pool-rotated");
                }
                self.counters.evictions.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                was_replaced_stale = true;
            }
        }

        let endpoint_addr = target.to_endpoint_addr()?;
        let connection = tokio::time::timeout(
            self.config.connect_timeout,
            self.endpoint.connect(endpoint_addr, super::options::MESH_POOL_ALPN),
        )
        .await
        .map_err(|_| molten_node_host::error::Failure::invalid_harness("mesh pool connect timed out"))?
        .map_err(error)?;

        if connection.remote_id() != target.endpoint_id {
            connection.close(IROH_REFUSED_CLOSE_CODE.into(), UNADMITTED_PEER_CLOSE_REASON);
            return Err(molten_node_host::error::Failure::invalid_harness(
                "mesh pool dial authenticated unexpected remote endpoint identity",
            ));
        }

        self.counters.pool_misses.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        self.counters.handshakes_completed.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        if was_replaced_stale {
            self.counters.reconnects.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }

        let seq = self.touch_seq.fetch_add(1, std::sync::atomic::Ordering::Relaxed).saturating_add(1);
        {
            let mut cache = self.cache.lock().await;
            if !cache.contains_key(&target.endpoint_id) {
                while cache.len() >= self.config.max_peers {
                    let Some(evict_id) =
                        cache.iter().min_by_key(|(_, entry)| entry.last_touch_seq).map(|(peer_id, _)| *peer_id)
                    else {
                        break;
                    };
                    if let Some(evicted) = cache.remove(&evict_id) {
                        evicted.connection.close(IROH_CLOSE_CODE.into(), b"mesh-pool-capacity-evict");
                    }
                    self.counters.evictions.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                }
            }
            let entry = super::options::CachedPeerConnection {
                connection: connection.clone(),
                streams_used: 1,
                last_touch_seq: seq,
            };
            if let Some(previous) = cache.insert(target.endpoint_id, entry) {
                previous.connection.close(IROH_CLOSE_CODE.into(), b"mesh-pool-replaced");
                self.counters.evictions.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            }
            debug_assert!(cache.len() <= self.config.max_peers);
        }
        debug_assert_eq!(connection.remote_id(), target.endpoint_id);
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
            self.counters.digest_acks_rejected.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            return Err(err);
        }
        let digest: [u8; COMPACT_DIGEST_ACK_BYTES] = ack_bytes.try_into().map_err(|_| {
            molten_node_host::error::Failure::invalid_harness("mesh pool compact digest ACK size mismatch")
        })?;
        self.counters.frames_sent.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        self.counters.digest_acks_verified.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        Ok(digest)
    }

    async fn invalidate_if_same(&self, peer_id: &iroh::EndpointId, broken: &iroh::endpoint::Connection) {
        let mut cache = self.cache.lock().await;
        if let Some(entry) = cache.get(peer_id)
            && entry.connection.stable_id() == broken.stable_id()
            && let Some(removed) = cache.remove(peer_id)
        {
            removed.connection.close(IROH_CLOSE_CODE.into(), b"mesh-pool-broken");
            self.counters.evictions.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
    }
}
