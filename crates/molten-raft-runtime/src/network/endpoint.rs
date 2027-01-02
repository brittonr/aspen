//! Live Iroh QUIC endpoint runtime operations (outbound sends, digest-ACK exchanges, shutdown)
//! for `molten-raft-runtime`.

pub(super) struct PeerHandle {
    pub(super) endpoint_addr: super::driver::PeerEndpointAddr,
    pub(super) control_tx: tokio::sync::mpsc::Sender<Vec<u8>>,
    pub(super) snapshot_slot: std::sync::Arc<super::io::LatestSnapshotSlot>,
}

/// Live Iroh QUIC transport for one Raft voter.
pub struct IrohPeerTransport {
    pub(super) endpoint: super::driver::QuicEndpoint,
    pub(super) local_addr: std::net::SocketAddr,
    pub(super) key: crate::protocol::ClusterKey,
    pub(super) relay_policy: super::MeshRelayPolicy,
    pub(super) pool: std::sync::Arc<super::PeerConnectionPool>,
    pub(super) peers: std::collections::BTreeMap<String, PeerHandle>,
    pub(super) counters: std::sync::Arc<super::TransportCounters>,
    pub(super) isolated: std::sync::Arc<std::sync::atomic::AtomicBool>,
    pub(super) shutdown: std::sync::Arc<std::sync::atomic::AtomicBool>,
    pub(super) tasks: Vec<tokio::task::JoinHandle<()>>,
}

impl std::fmt::Debug for IrohPeerTransport {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("IrohPeerTransport")
            .field("local_addr", &self.local_addr)
            .field("relay_policy", &self.relay_policy)
            .field("peer_count", &self.peers.len())
            .finish()
    }
}

impl IrohPeerTransport {
    /// Actual bound UDP socket address (useful when `bind_addr` used port `0`).
    #[must_use]
    pub const fn local_addr(&self) -> std::net::SocketAddr {
        self.local_addr
    }

    /// Configured relay roaming policy for this transport.
    #[must_use]
    pub const fn relay_policy(&self) -> &super::MeshRelayPolicy {
        &self.relay_policy
    }

    /// Shared transport telemetry counters (including pool hits/misses/evictions/digest ACKs).
    #[must_use]
    pub fn counters(&self) -> &std::sync::Arc<super::TransportCounters> {
        &self.counters
    }

    /// Persistent peer connection pool backing outbound streams.
    #[must_use]
    pub fn connection_pool(&self) -> &std::sync::Arc<super::PeerConnectionPool> {
        &self.pool
    }

    /// Enqueue an outbound frame to `frame.envelope.to` without blocking the Raft step loop.
    pub fn send(&self, frame: &crate::protocol::WireFrame) {
        if self.isolated.load(std::sync::atomic::Ordering::Acquire)
            || self.shutdown.load(std::sync::atomic::Ordering::Acquire)
        {
            return;
        }
        let Some(peer) = self.peers.get(&frame.envelope.to) else {
            return;
        };
        let Ok(encoded) = crate::protocol::encode_frame(&self.key, frame) else {
            self.counters.frames_dropped.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            return;
        };
        if frame.is_snapshot() {
            peer.snapshot_slot.replace(encoded);
        } else if peer.control_tx.try_send(encoded).is_err() {
            self.counters.frames_dropped.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
    }

    /// Send one authenticated frame over the persistent `molten/mesh-pool/2` bidirectional stream
    /// and verify the peer's compact 32-byte BLAKE3 digest acknowledgement (never echoing the full
    /// payload). Automatically evicts and reconnects once if a cached connection broke.
    pub async fn send_frame_with_digest_ack(
        &self,
        frame: &crate::protocol::WireFrame,
        timeout: std::time::Duration,
    ) -> Result<[u8; super::COMPACT_DIGEST_ACK_BYTES], crate::member::NodeError> {
        if self.isolated.load(std::sync::atomic::Ordering::Acquire) {
            return Err(crate::member::NodeError::Transport("transport is isolated".to_owned()));
        }
        if self.shutdown.load(std::sync::atomic::Ordering::Acquire) {
            return Err(crate::member::NodeError::ShuttingDown);
        }
        let Some(peer) = self.peers.get(&frame.envelope.to) else {
            return Err(crate::member::NodeError::Transport(format!("unknown peer '{}'", frame.envelope.to)));
        };
        let encoded = crate::protocol::encode_frame(&self.key, frame)?;
        debug_assert!(!encoded.is_empty());
        debug_assert!(!frame.envelope.to.is_empty());
        let (conn, was_reused) = self
            .pool
            .acquire(&self.endpoint, &peer.endpoint_addr, super::MESH_POOL_ALPN, super::CONNECT_TIMEOUT)
            .await?;

        match super::framing::send_bi_with_digest_ack(&conn, &encoded, timeout, &self.counters).await {
            Ok(digest) => Ok(digest),
            Err(_first_err) if was_reused => {
                self.pool.invalidate_if_same(&peer.endpoint_addr.id, &conn).await;
                self.counters.pool_reconnects.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let (fresh, _reused) = self
                    .pool
                    .acquire(&self.endpoint, &peer.endpoint_addr, super::MESH_POOL_ALPN, super::CONNECT_TIMEOUT)
                    .await?;
                match super::framing::send_bi_with_digest_ack(&fresh, &encoded, timeout, &self.counters).await {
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

    /// Gracefully close all pooled connections, background transport tasks, and the underlying
    /// Iroh QUIC endpoint.
    pub async fn close(self) {
        self.shutdown.store(true, std::sync::atomic::Ordering::Release);
        debug_assert!(self.shutdown.load(std::sync::atomic::Ordering::Acquire));
        debug_assert!(self.local_addr.port() > 0);
        for peer in self.peers.values() {
            peer.snapshot_slot.notify.notify_waiters();
        }
        drop(self.peers);
        self.pool.clear().await;
        self.endpoint.begin_close().await;
        for mut handle in self.tasks {
            match tokio::time::timeout(std::time::Duration::from_secs(2), &mut handle).await {
                Ok(Ok(())) => {}
                Ok(Err(err)) => {
                    if !err.is_cancelled() {
                        self.counters.frames_dropped.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    }
                }
                Err(_) => {
                    handle.abort();
                    if let Err(err) = handle.await
                        && !err.is_cancelled()
                    {
                        self.counters.frames_dropped.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    }
                }
            }
        }
        self.endpoint.finish_close().await;
    }
}
