//! Asynchronous ingress and per-peer control/snapshot egress loops for
//! [`super::IrohRaftTransport`].

use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering;
use std::time::Duration;

use tokio::sync::Notify;
use tokio::sync::mpsc;

use super::CONNECT_TIMEOUT;
use super::IO_TIMEOUT;
use super::MESH_POOL_ALPN;
use super::PeerConnectionPool;
use super::SNAPSHOT_IO_TIMEOUT;
use super::TransportCounters;
use super::compute_compact_digest_ack;
use super::framing::read_framed;
use super::framing::write_framed;
use super::framing::write_uni_frame;
use crate::node::RuntimeError;
use crate::wire::ClusterKey;
use crate::wire::RuntimeFrame;
use crate::wire::decode_frame;

/// Latest-wins slot for outbound `InstallSnapshot` frames to one peer.
#[derive(Default)]
pub(super) struct LatestSnapshotSlot {
    pending: std::sync::Mutex<Option<Vec<u8>>>,
    pub(super) notify: Notify,
}

impl LatestSnapshotSlot {
    pub(super) fn replace(&self, frame: Vec<u8>) {
        if let Ok(mut guard) = self.pending.lock() {
            *guard = Some(frame);
        }
        self.notify.notify_one();
    }

    fn take(&self) -> Option<Vec<u8>> {
        self.pending.lock().ok().and_then(|mut guard| guard.take())
    }
}

pub(super) struct ControlSenderConfig {
    pub(super) endpoint: iroh::Endpoint,
    pub(super) pool: Arc<PeerConnectionPool>,
    pub(super) peer_addr: iroh::EndpointAddr,
    pub(super) rx: mpsc::Receiver<Vec<u8>>,
    pub(super) isolated: Arc<AtomicBool>,
    pub(super) shutdown: Arc<AtomicBool>,
}

pub(super) fn spawn_control_sender(config: ControlSenderConfig) -> tokio::task::JoinHandle<()> {
    let ControlSenderConfig {
        endpoint,
        pool,
        peer_addr,
        mut rx,
        isolated,
        shutdown,
    } = config;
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
    })
}

pub(super) struct SnapshotSenderConfig {
    pub(super) endpoint: iroh::Endpoint,
    pub(super) pool: Arc<PeerConnectionPool>,
    pub(super) peer_addr: iroh::EndpointAddr,
    pub(super) slot: Arc<LatestSnapshotSlot>,
    pub(super) counters: Arc<TransportCounters>,
    pub(super) isolated: Arc<AtomicBool>,
    pub(super) shutdown: Arc<AtomicBool>,
}

pub(super) fn spawn_snapshot_sender(config: SnapshotSenderConfig) -> tokio::task::JoinHandle<()> {
    let SnapshotSenderConfig {
        endpoint,
        pool,
        peer_addr,
        slot,
        counters,
        isolated,
        shutdown,
    } = config;
    tokio::spawn(async move {
        while !shutdown.load(Ordering::Acquire) {
            if let Some(bytes) = slot.take() {
                if isolated.load(Ordering::Acquire) {
                    let _ = pool.evict_peer(&peer_addr.id).await;
                    continue;
                }
                if send_one_pooled_frame(&endpoint, &pool, &peer_addr, &bytes, SNAPSHOT_IO_TIMEOUT).await.is_err() {
                    counters.frames_dropped.fetch_add(1, Ordering::Relaxed);
                }
            } else {
                slot.notify.notified().await;
            }
        }
    })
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

pub(super) struct IngressLoopConfig {
    pub(super) endpoint: iroh::Endpoint,
    pub(super) local_node_id: String,
    pub(super) key: ClusterKey,
    pub(super) allowed_senders: Arc<BTreeMap<iroh::EndpointId, String>>,
    pub(super) ingress_tx: mpsc::Sender<RuntimeFrame>,
    pub(super) counters: Arc<TransportCounters>,
    pub(super) isolated: Arc<AtomicBool>,
    pub(super) shutdown: Arc<AtomicBool>,
}

const MAX_ACTIVE_INGRESS_CONN_TASKS: usize = 256;

pub(super) fn spawn_ingress_loop(config: IngressLoopConfig) -> tokio::task::JoinHandle<()> {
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
        let mut conn_tasks: tokio::task::JoinSet<()> = tokio::task::JoinSet::new();
        while let Some(incoming) = endpoint.accept().await {
            while let Some(res) = conn_tasks.try_join_next() {
                if let Err(err) = res
                    && !err.is_cancelled()
                {
                    counters.frames_dropped.fetch_add(1, Ordering::Relaxed);
                }
            }
            if shutdown.load(Ordering::Acquire) {
                break;
            }
            if conn_tasks.len() >= MAX_ACTIVE_INGRESS_CONN_TASKS {
                counters.frames_dropped.fetch_add(1, Ordering::Relaxed);
                continue;
            }
            let local_node_id = local_node_id.clone();
            let key = key.clone();
            let allowed_senders = Arc::clone(&allowed_senders);
            let ingress_tx = ingress_tx.clone();
            let counters = Arc::clone(&counters);
            let isolated = Arc::clone(&isolated);
            let shutdown = Arc::clone(&shutdown);

            let _abort = conn_tasks.spawn(async move {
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

                // Run bidirectional compact-digest-ACK handler and unidirectional Raft consensus
                // stream handler concurrently on the same bounded connection task.
                let bi_loop = async {
                    while !shutdown.load(Ordering::Acquire) {
                        let Ok((mut send, mut recv)) = conn.accept_bi().await else {
                            break;
                        };
                        if isolated.load(Ordering::Acquire) {
                            continue;
                        }
                        let Ok(raw) = read_framed(&mut recv, SNAPSHOT_IO_TIMEOUT).await else {
                            counters.frames_rejected.fetch_add(1, Ordering::Relaxed);
                            continue;
                        };
                        let frame_ctx = InboundFrameContext {
                            key: &key,
                            expected_peer_id: &expected_peer_id,
                            local_node_id: &local_node_id,
                            ingress_tx: &ingress_tx,
                            counters: &counters,
                        };
                        if handle_inbound_raw_frame(&frame_ctx, &raw) {
                            let compact_ack = compute_compact_digest_ack(&raw);
                            if write_framed(&mut send, &compact_ack, IO_TIMEOUT).await.is_err() {
                                counters.frames_dropped.fetch_add(1, Ordering::Relaxed);
                            }
                        }
                    }
                };

                let uni_loop = async {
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
                        let frame_ctx = InboundFrameContext {
                            key: &key,
                            expected_peer_id: &expected_peer_id,
                            local_node_id: &local_node_id,
                            ingress_tx: &ingress_tx,
                            counters: &counters,
                        };
                        let _ = handle_inbound_raw_frame(&frame_ctx, &raw);
                    }
                };

                tokio::join!(bi_loop, uni_loop);
            });
        }
        conn_tasks.abort_all();
        while let Some(res) = conn_tasks.join_next().await {
            if let Err(err) = res
                && !err.is_cancelled()
            {
                counters.frames_dropped.fetch_add(1, Ordering::Relaxed);
            }
        }
    })
}

struct InboundFrameContext<'a> {
    key: &'a ClusterKey,
    expected_peer_id: &'a str,
    local_node_id: &'a str,
    ingress_tx: &'a mpsc::Sender<RuntimeFrame>,
    counters: &'a TransportCounters,
}

fn handle_inbound_raw_frame(ctx: &InboundFrameContext<'_>, raw: &[u8]) -> bool {
    match decode_frame(ctx.key, raw) {
        Ok(frame) => {
            if frame.envelope.from != ctx.expected_peer_id || frame.envelope.to != ctx.local_node_id {
                ctx.counters.frames_unauthenticated.fetch_add(1, Ordering::Relaxed);
                return false;
            }
            ctx.counters.frames_received.fetch_add(1, Ordering::Relaxed);
            if ctx.ingress_tx.try_send(frame).is_err() {
                ctx.counters.frames_dropped.fetch_add(1, Ordering::Relaxed);
                return false;
            }
            true
        }
        Err(RuntimeError::Unauthenticated(_)) => {
            ctx.counters.frames_unauthenticated.fetch_add(1, Ordering::Relaxed);
            false
        }
        Err(_) => {
            ctx.counters.frames_rejected.fetch_add(1, Ordering::Relaxed);
            false
        }
    }
}
