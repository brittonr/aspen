//! Live Iroh QUIC endpoint runtime operations (outbound sends, digest-ACK exchanges, shutdown)
//! for `molten-raft-runtime`.

use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering;
use std::time::Duration;

use tokio::sync::mpsc;

use super::COMPACT_DIGEST_ACK_BYTES;
use super::CONNECT_TIMEOUT;
use super::MESH_POOL_ALPN;
use super::MeshRelayPolicy;
use super::PeerConnectionPool;
use super::TransportCounters;
use super::framing::send_bi_with_digest_ack;
use super::io::LatestSnapshotSlot;
use crate::node::RuntimeError;
use crate::wire::ClusterKey;
use crate::wire::RuntimeFrame;
use crate::wire::encode_frame;

pub(super) struct PeerHandle {
    pub(super) endpoint_addr: iroh::EndpointAddr,
    pub(super) control_tx: mpsc::Sender<Vec<u8>>,
    pub(super) snapshot_slot: Arc<LatestSnapshotSlot>,
}

/// Live Iroh QUIC transport for one Raft voter.
pub struct IrohRaftTransport {
    pub(super) endpoint: iroh::Endpoint,
    pub(super) local_addr: SocketAddr,
    pub(super) key: ClusterKey,
    pub(super) relay_policy: MeshRelayPolicy,
    pub(super) pool: Arc<PeerConnectionPool>,
    pub(super) peers: BTreeMap<String, PeerHandle>,
    pub(super) counters: Arc<TransportCounters>,
    pub(super) isolated: Arc<AtomicBool>,
    pub(super) shutdown: Arc<AtomicBool>,
    pub(super) tasks: Vec<tokio::task::JoinHandle<()>>,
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

impl IrohRaftTransport {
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

    /// Gracefully close all pooled connections, background transport tasks, and the underlying
    /// Iroh QUIC endpoint.
    pub async fn close(self) {
        self.shutdown.store(true, Ordering::Release);
        for peer in self.peers.values() {
            peer.snapshot_slot.notify.notify_waiters();
        }
        drop(self.peers);
        self.pool.clear().await;
        self.endpoint.close().await;
        for mut handle in self.tasks {
            match tokio::time::timeout(Duration::from_secs(2), &mut handle).await {
                Ok(Ok(())) => {}
                Ok(Err(err)) => {
                    if !err.is_cancelled() {
                        self.counters.frames_dropped.fetch_add(1, Ordering::Relaxed);
                    }
                }
                Err(_) => {
                    handle.abort();
                    if let Err(err) = handle.await
                        && !err.is_cancelled()
                    {
                        self.counters.frames_dropped.fetch_add(1, Ordering::Relaxed);
                    }
                }
            }
        }
    }
}
