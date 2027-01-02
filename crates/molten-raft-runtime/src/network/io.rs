//! Asynchronous ingress and per-peer control/snapshot egress loops for
//! [`super::IrohPeerTransport`].

/// Latest-wins slot for outbound `InstallSnapshot` frames to one peer.
#[derive(Default)]
pub(super) struct LatestSnapshotSlot {
    pending: std::sync::Mutex<Option<Vec<u8>>>,
    pub(super) notify: tokio::sync::Notify,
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
    pub(super) endpoint: super::driver::QuicEndpoint,
    pub(super) pool: std::sync::Arc<super::PeerConnectionPool>,
    pub(super) peer_addr: super::driver::PeerEndpointAddr,
    pub(super) rx: tokio::sync::mpsc::Receiver<Vec<u8>>,
    pub(super) isolated: std::sync::Arc<std::sync::atomic::AtomicBool>,
    pub(super) shutdown: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

pub(super) fn spawn_control_sender(config: ControlSenderConfig) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let mut rx = config.rx;
        while let Some(bytes) = rx.recv().await {
            if config.shutdown.load(std::sync::atomic::Ordering::Acquire) {
                break;
            }
            if config.isolated.load(std::sync::atomic::Ordering::Acquire) {
                let _ = config.pool.evict_peer(&config.peer_addr.id).await;
                continue;
            }
            if send_one_pooled_frame(&config.endpoint, &config.pool, &config.peer_addr, &bytes, super::IO_TIMEOUT)
                .await
                .is_err()
            {
                // Drain stale queued control frames so recovery immediately sends the freshest Raft state.
                while rx.try_recv().is_ok() {}
            }
        }
    })
}

pub(super) struct SnapshotSenderConfig {
    pub(super) endpoint: super::driver::QuicEndpoint,
    pub(super) pool: std::sync::Arc<super::PeerConnectionPool>,
    pub(super) peer_addr: super::driver::PeerEndpointAddr,
    pub(super) slot: std::sync::Arc<LatestSnapshotSlot>,
    pub(super) counters: std::sync::Arc<super::TransportCounters>,
    pub(super) isolated: std::sync::Arc<std::sync::atomic::AtomicBool>,
    pub(super) shutdown: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

pub(super) fn spawn_snapshot_sender(config: SnapshotSenderConfig) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        while !config.shutdown.load(std::sync::atomic::Ordering::Acquire) {
            if let Some(bytes) = config.slot.take() {
                if config.isolated.load(std::sync::atomic::Ordering::Acquire) {
                    let _ = config.pool.evict_peer(&config.peer_addr.id).await;
                    continue;
                }
                if send_one_pooled_frame(
                    &config.endpoint,
                    &config.pool,
                    &config.peer_addr,
                    &bytes,
                    super::SNAPSHOT_IO_TIMEOUT,
                )
                .await
                .is_err()
                {
                    config.counters.frames_dropped.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                }
            } else {
                config.slot.notify.notified().await;
            }
        }
    })
}

async fn send_one_pooled_frame(
    endpoint: &super::driver::QuicEndpoint,
    pool: &super::PeerConnectionPool,
    peer_addr: &super::driver::PeerEndpointAddr,
    bytes: &[u8],
    timeout: std::time::Duration,
) -> Result<(), ()> {
    debug_assert!(!bytes.is_empty());
    debug_assert!(!timeout.is_zero());
    let (conn, was_reused) = pool
        .acquire(endpoint, peer_addr, super::MESH_POOL_ALPN, super::CONNECT_TIMEOUT)
        .await
        .map_err(|_| ())?;

    match super::framing::write_uni_frame(&conn, bytes, timeout).await {
        Ok(()) => Ok(()),
        Err(()) if was_reused => {
            pool.invalidate_if_same(&peer_addr.id, &conn).await;
            let (fresh, _) = pool
                .acquire(endpoint, peer_addr, super::MESH_POOL_ALPN, super::CONNECT_TIMEOUT)
                .await
                .map_err(|_| ())?;
            if super::framing::write_uni_frame(&fresh, bytes, timeout).await.is_err() {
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
    pub(super) endpoint: super::driver::QuicEndpoint,
    pub(super) local_node_id: String,
    pub(super) key: crate::protocol::ClusterKey,
    pub(super) allowed_senders: std::sync::Arc<std::collections::BTreeMap<iroh_base::PublicKey, String>>,
    pub(super) ingress_tx: tokio::sync::mpsc::Sender<crate::protocol::WireFrame>,
    pub(super) counters: std::sync::Arc<super::TransportCounters>,
    pub(super) isolated: std::sync::Arc<std::sync::atomic::AtomicBool>,
    pub(super) shutdown: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

const MAX_ACTIVE_INGRESS_CONN_TASKS: usize = 256;

struct PeerConnectionContext {
    local_node_id: String,
    key: crate::protocol::ClusterKey,
    allowed_senders: std::sync::Arc<std::collections::BTreeMap<iroh_base::PublicKey, String>>,
    ingress_tx: tokio::sync::mpsc::Sender<crate::protocol::WireFrame>,
    counters: std::sync::Arc<super::TransportCounters>,
    isolated: std::sync::Arc<std::sync::atomic::AtomicBool>,
    shutdown: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

async fn serve_incoming_peer_connection(incoming: super::driver::QuicIncoming, ctx: PeerConnectionContext) {
    let Ok(conn) = tokio::time::timeout(super::IO_TIMEOUT, incoming.accept()).await else {
        return;
    };
    let Ok(conn) = conn else {
        return;
    };
    let Some(remote_id) = conn.remote_id() else {
        ctx.counters.frames_unauthenticated.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        return;
    };
    let Some(expected_peer_id) = ctx.allowed_senders.get(&remote_id).cloned() else {
        ctx.counters.frames_unauthenticated.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        return;
    };
    debug_assert!(!expected_peer_id.is_empty());
    debug_assert!(!ctx.local_node_id.is_empty());
    let frame_ctx = InboundFrameContext {
        key: &ctx.key,
        expected_peer_id: &expected_peer_id,
        local_node_id: &ctx.local_node_id,
        ingress_tx: &ctx.ingress_tx,
        counters: &ctx.counters,
    };

    let bi_loop = async {
        while !ctx.shutdown.load(std::sync::atomic::Ordering::Acquire) {
            let Ok((mut send, mut recv)) = conn.accept_bi().await else {
                break;
            };
            if ctx.isolated.load(std::sync::atomic::Ordering::Acquire) {
                continue;
            }
            let Ok(raw) = super::framing::read_framed(&mut recv, super::SNAPSHOT_IO_TIMEOUT).await else {
                ctx.counters.frames_rejected.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                continue;
            };
            if handle_inbound_raw_frame(&frame_ctx, &raw) {
                let compact_ack = super::compute_compact_digest_ack(&raw);
                if super::framing::write_framed(&mut send, &compact_ack, super::IO_TIMEOUT).await.is_err() {
                    ctx.counters.frames_dropped.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                }
            }
        }
    };
    let uni_loop = async {
        while !ctx.shutdown.load(std::sync::atomic::Ordering::Acquire) {
            let Ok(mut recv) = conn.accept_uni().await else {
                break;
            };
            if ctx.isolated.load(std::sync::atomic::Ordering::Acquire) {
                continue;
            }
            let Ok(raw) = super::framing::read_framed(&mut recv, super::SNAPSHOT_IO_TIMEOUT).await else {
                ctx.counters.frames_rejected.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                continue;
            };
            let _ = handle_inbound_raw_frame(&frame_ctx, &raw);
        }
    };
    tokio::join!(bi_loop, uni_loop);
}

pub(super) fn spawn_ingress_loop(config: IngressLoopConfig) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let mut conn_tasks: tokio::task::JoinSet<()> = tokio::task::JoinSet::new();
        while let Some(incoming) = config.endpoint.accept().await {
            while let Some(res) = conn_tasks.try_join_next() {
                if let Err(err) = res
                    && !err.is_cancelled()
                {
                    config.counters.frames_dropped.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                }
            }
            if config.shutdown.load(std::sync::atomic::Ordering::Acquire) {
                break;
            }
            if conn_tasks.len() >= MAX_ACTIVE_INGRESS_CONN_TASKS {
                config.counters.frames_dropped.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                continue;
            }
            let ctx = PeerConnectionContext {
                local_node_id: config.local_node_id.clone(),
                key: config.key.clone(),
                allowed_senders: std::sync::Arc::clone(&config.allowed_senders),
                ingress_tx: config.ingress_tx.clone(),
                counters: std::sync::Arc::clone(&config.counters),
                isolated: std::sync::Arc::clone(&config.isolated),
                shutdown: std::sync::Arc::clone(&config.shutdown),
            };
            let _abort = conn_tasks.spawn(serve_incoming_peer_connection(incoming, ctx));
        }
        conn_tasks.abort_all();
        while let Some(res) = conn_tasks.join_next().await {
            if let Err(err) = res
                && !err.is_cancelled()
            {
                config.counters.frames_dropped.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            }
        }
    })
}

struct InboundFrameContext<'a> {
    key: &'a crate::protocol::ClusterKey,
    expected_peer_id: &'a str,
    local_node_id: &'a str,
    ingress_tx: &'a tokio::sync::mpsc::Sender<crate::protocol::WireFrame>,
    counters: &'a super::TransportCounters,
}

fn handle_inbound_raw_frame(ctx: &InboundFrameContext<'_>, raw: &[u8]) -> bool {
    match crate::protocol::decode_frame(ctx.key, raw) {
        Ok(frame) => {
            if frame.envelope.from != ctx.expected_peer_id || frame.envelope.to != ctx.local_node_id {
                ctx.counters.frames_unauthenticated.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                return false;
            }
            ctx.counters.frames_received.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            if ctx.ingress_tx.try_send(frame).is_err() {
                ctx.counters.frames_dropped.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                return false;
            }
            true
        }
        Err(crate::member::NodeError::Unauthenticated(_)) => {
            ctx.counters.frames_unauthenticated.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            false
        }
        Err(_) => {
            ctx.counters.frames_rejected.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            false
        }
    }
}
