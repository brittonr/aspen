//! Mutual-authenticated Iroh QUIC peer transport for `molten-raft-runtime`.
//!
//! Each voter binds a single direct `iroh::Endpoint` (`RelayMode::Disabled`,
//! `PortmapperConfig::Disabled`) with a deterministic Ed25519 identity derived
//! from `(ClusterKey, node_id)`. Control frames (votes, pre-votes, heartbeats,
//! appends, `TimeoutNow`) and snapshot transfers use separate per-peer send
//! lanes so large `InstallSnapshot` payloads never head-of-line-block heartbeats
//! or elections.

use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::AtomicU64;
use std::sync::atomic::Ordering;
use std::time::Duration;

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

const FRAME_PREFIX_BYTES: usize = 8;
const CONNECT_TIMEOUT: Duration = Duration::from_millis(500);
const IO_TIMEOUT: Duration = Duration::from_secs(5);
const SNAPSHOT_IO_TIMEOUT: Duration = Duration::from_secs(30);
const CONTROL_CHANNEL_CAPACITY: usize = 256;
const INGRESS_CHANNEL_CAPACITY: usize = 512;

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
}

/// Live Iroh QUIC transport for one Raft voter.
pub struct IrohRaftTransport {
    endpoint: iroh::Endpoint,
    local_addr: SocketAddr,
    key: ClusterKey,
    peers: BTreeMap<String, PeerHandle>,
    counters: Arc<TransportCounters>,
    isolated: Arc<AtomicBool>,
    shutdown: Arc<AtomicBool>,
}

impl std::fmt::Debug for IrohRaftTransport {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("IrohRaftTransport")
            .field("local_addr", &self.local_addr)
            .field("peer_count", &self.peers.len())
            .finish()
    }
}

impl IrohRaftTransport {
    /// Bind the local Iroh QUIC endpoint and spawn ingress + per-peer egress tasks.
    pub async fn bind(
        node_id: &str,
        bind_addr: SocketAddr,
        peer_addrs: &BTreeMap<String, SocketAddr>,
        key: ClusterKey,
        isolated: Arc<AtomicBool>,
        shutdown: Arc<AtomicBool>,
    ) -> Result<(Self, mpsc::Receiver<RuntimeFrame>), RuntimeError> {
        let secret_key = key.derive_iroh_secret_key(node_id);
        let endpoint = iroh::Endpoint::builder(iroh::endpoint::presets::Minimal)
            .relay_mode(iroh::RelayMode::Disabled)
            .portmapper_config(iroh::endpoint::PortmapperConfig::Disabled)
            .clear_ip_transports()
            .bind_addr(bind_addr)
            .map_err(|error| RuntimeError::Transport(format!("configure iroh bind_addr: {error}")))?
            .secret_key(secret_key)
            .alpns(vec![RAFT_RUNTIME_ALPN.to_vec()])
            .bind()
            .await
            .map_err(|error| RuntimeError::Transport(format!("bind iroh endpoint: {error}")))?;

        let local_addr = endpoint.bound_sockets().into_iter().next().unwrap_or(bind_addr);

        let counters = Arc::new(TransportCounters::default());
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

            let peer_addr = iroh::EndpointAddr::from_parts(remote_id, [iroh::TransportAddr::Ip(*peer_socket)]);

            spawn_control_sender(
                endpoint.clone(),
                peer_addr.clone(),
                control_rx,
                Arc::clone(&isolated),
                Arc::clone(&shutdown),
            );
            spawn_snapshot_sender(
                endpoint.clone(),
                peer_addr,
                Arc::clone(&snapshot_slot),
                Arc::clone(&isolated),
                Arc::clone(&shutdown),
            );

            peers.insert(peer_id.clone(), PeerHandle {
                control_tx,
                snapshot_slot,
            });
        }

        let (ingress_tx, ingress_rx) = mpsc::channel::<RuntimeFrame>(INGRESS_CHANNEL_CAPACITY);
        spawn_ingress_loop(
            endpoint.clone(),
            node_id.to_owned(),
            key.clone(),
            Arc::new(allowed_senders),
            ingress_tx,
            Arc::clone(&counters),
            Arc::clone(&isolated),
            Arc::clone(&shutdown),
        );

        Ok((
            Self {
                endpoint,
                local_addr,
                key,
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

    /// Shared transport telemetry counters.
    #[must_use]
    pub fn counters(&self) -> &Arc<TransportCounters> {
        &self.counters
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

    /// Gracefully close the underlying Iroh QUIC endpoint.
    pub async fn close(self) {
        self.shutdown.store(true, Ordering::Release);
        for peer in self.peers.values() {
            peer.snapshot_slot.notify.notify_waiters();
        }
        self.endpoint.close().await;
    }
}

fn spawn_control_sender(
    endpoint: iroh::Endpoint,
    peer_addr: iroh::EndpointAddr,
    mut rx: mpsc::Receiver<Vec<u8>>,
    isolated: Arc<AtomicBool>,
    shutdown: Arc<AtomicBool>,
) {
    tokio::spawn(async move {
        let mut cached_conn: Option<iroh::endpoint::Connection> = None;
        while let Some(bytes) = rx.recv().await {
            if shutdown.load(Ordering::Acquire) {
                break;
            }
            if isolated.load(Ordering::Acquire) {
                cached_conn = None;
                continue;
            }
            if send_one_frame(&endpoint, &peer_addr, &mut cached_conn, &bytes, IO_TIMEOUT).await.is_err() {
                cached_conn = None;
                // Drain stale queued control frames so recovery immediately sends the freshest Raft state.
                while rx.try_recv().is_ok() {}
            }
        }
    });
}

fn spawn_snapshot_sender(
    endpoint: iroh::Endpoint,
    peer_addr: iroh::EndpointAddr,
    slot: Arc<LatestSnapshotSlot>,
    isolated: Arc<AtomicBool>,
    shutdown: Arc<AtomicBool>,
) {
    tokio::spawn(async move {
        let mut cached_conn: Option<iroh::endpoint::Connection> = None;
        while !shutdown.load(Ordering::Acquire) {
            if let Some(bytes) = slot.take() {
                if isolated.load(Ordering::Acquire) {
                    cached_conn = None;
                    continue;
                }
                if send_one_frame(&endpoint, &peer_addr, &mut cached_conn, &bytes, SNAPSHOT_IO_TIMEOUT).await.is_err() {
                    cached_conn = None;
                }
            } else {
                slot.notify.notified().await;
            }
        }
    });
}

async fn send_one_frame(
    endpoint: &iroh::Endpoint,
    peer_addr: &iroh::EndpointAddr,
    cached_conn: &mut Option<iroh::endpoint::Connection>,
    bytes: &[u8],
    timeout: Duration,
) -> Result<(), ()> {
    let conn = if let Some(existing) = cached_conn.as_ref() {
        if existing.close_reason().is_none() {
            existing.clone()
        } else {
            let fresh = connect_peer(endpoint, peer_addr, CONNECT_TIMEOUT).await?;
            *cached_conn = Some(fresh.clone());
            fresh
        }
    } else {
        let fresh = connect_peer(endpoint, peer_addr, CONNECT_TIMEOUT).await?;
        *cached_conn = Some(fresh.clone());
        fresh
    };

    let mut send = tokio::time::timeout(timeout, conn.open_uni()).await.map_err(|_| ())?.map_err(|_| ())?;
    write_framed(&mut send, bytes, timeout).await
}

async fn connect_peer(
    endpoint: &iroh::Endpoint,
    peer_addr: &iroh::EndpointAddr,
    timeout: Duration,
) -> Result<iroh::endpoint::Connection, ()> {
    tokio::time::timeout(timeout, endpoint.connect(peer_addr.clone(), RAFT_RUNTIME_ALPN))
        .await
        .map_err(|_| ())?
        .map_err(|_| ())
}

async fn write_framed(send: &mut iroh::endpoint::SendStream, payload: &[u8], timeout: Duration) -> Result<(), ()> {
    let len = u64::try_from(payload.len()).map_err(|_| ())?;
    let prefix = len.to_be_bytes();
    tokio::time::timeout(timeout, send.write_all(&prefix)).await.map_err(|_| ())?.map_err(|_| ())?;
    tokio::time::timeout(timeout, send.write_all(payload)).await.map_err(|_| ())?.map_err(|_| ())?;
    send.finish().map_err(|_| ())
}

#[allow(clippy::too_many_arguments)]
fn spawn_ingress_loop(
    endpoint: iroh::Endpoint,
    local_node_id: String,
    key: ClusterKey,
    allowed_senders: Arc<BTreeMap<iroh::EndpointId, String>>,
    ingress_tx: mpsc::Sender<RuntimeFrame>,
    counters: Arc<TransportCounters>,
    isolated: Arc<AtomicBool>,
    shutdown: Arc<AtomicBool>,
) {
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
                    match decode_frame(&key, &raw) {
                        Ok(frame) => {
                            if frame.envelope.from != expected_peer_id || frame.envelope.to != local_node_id {
                                counters.frames_unauthenticated.fetch_add(1, Ordering::Relaxed);
                                continue;
                            }
                            counters.frames_received.fetch_add(1, Ordering::Relaxed);
                            if ingress_tx.try_send(frame).is_err() {
                                counters.frames_dropped.fetch_add(1, Ordering::Relaxed);
                            }
                        }
                        Err(RuntimeError::Unauthenticated(_)) => {
                            counters.frames_unauthenticated.fetch_add(1, Ordering::Relaxed);
                        }
                        Err(_) => {
                            counters.frames_rejected.fetch_add(1, Ordering::Relaxed);
                        }
                    }
                }
            });
        }
    });
}

async fn read_framed(recv: &mut iroh::endpoint::RecvStream, timeout: Duration) -> Result<Vec<u8>, ()> {
    let mut prefix = [0_u8; FRAME_PREFIX_BYTES];
    tokio::time::timeout(timeout, recv.read_exact(&mut prefix)).await.map_err(|_| ())?.map_err(|_| ())?;
    let payload_len_u64 = u64::from_be_bytes(prefix);
    let max_u64 = u64::try_from(MAX_FRAME_BYTES).map_err(|_| ())?;
    if payload_len_u64 == 0 || payload_len_u64 > max_u64 {
        return Err(());
    }
    let payload_len = usize::try_from(payload_len_u64).map_err(|_| ())?;
    let mut buf = vec![0_u8; payload_len];
    tokio::time::timeout(timeout, recv.read_exact(&mut buf)).await.map_err(|_| ())?.map_err(|_| ())?;
    Ok(buf)
}
