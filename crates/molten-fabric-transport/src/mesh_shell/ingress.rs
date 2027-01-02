//! Bounded concurrent ingress handle, stats, and fault-injection modes for [`IrohPeerMesh`].

// r[impl molten.fabric_transport.bounded_concurrent_ingress]
// r[impl molten.fabric_transport.pooled_multiplexed_mesh]

use super::*;

/// Deterministic fault mode for planted negative tests.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum FaultMode {
    Normal,
    WithholdAck,
    WrongStreamIdAck,
    CorruptDigestAck,
    DelayBeforeAckMs(u64),
}

/// Snapshot of bounded connection and stream admission metrics.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AcceptorStats {
    pub accepted_connections: u64,
    pub rejected_saturated_connections: u64,
    pub rejected_unadmitted_connections: u64,
    pub frames_acked: u64,
    pub heartbeats_received: u64,
    pub streams_rejected: u64,
}

#[derive(Default)]
pub(super) struct Counters {
    pub(super) accepted_connections: std::sync::atomic::AtomicU64,
    pub(super) rejected_saturated_connections: std::sync::atomic::AtomicU64,
    pub(super) rejected_unadmitted_connections: std::sync::atomic::AtomicU64,
    pub(super) frames_acked: std::sync::atomic::AtomicU64,
    pub(super) heartbeats_received: std::sync::atomic::AtomicU64,
    pub(super) streams_rejected: std::sync::atomic::AtomicU64,
}

/// One authenticated request received on `molten/mesh-pool/2`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReceivedRequest {
    pub remote_id: iroh::EndpointId,
    pub request: DecodedRequest,
}

/// Running handle to a bounded concurrent acceptor task set on [`IrohPeerMesh`].
///
/// Lock order: `received_requests` and `received_heartbeats` are independent leaf mutexes and are
/// never acquired together.
pub struct AcceptorHandle {
    counters: std::sync::Arc<Counters>,
    received_requests: std::sync::Arc<tokio::sync::Mutex<Vec<ReceivedRequest>>>,
    received_heartbeats: std::sync::Arc<tokio::sync::Mutex<Vec<HeartbeatLivenessFrame>>>,
    shutdown_tx: tokio::sync::watch::Sender<bool>,
    task: tokio::task::JoinHandle<()>,
}

impl std::fmt::Debug for AcceptorHandle {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("AcceptorHandle").field("stats", &self.stats()).finish()
    }
}

impl AcceptorHandle {
    pub fn stats(&self) -> AcceptorStats {
        AcceptorStats {
            accepted_connections: self.counters.accepted_connections.load(std::sync::atomic::Ordering::Relaxed),
            rejected_saturated_connections: self
                .counters
                .rejected_saturated_connections
                .load(std::sync::atomic::Ordering::Relaxed),
            rejected_unadmitted_connections: self
                .counters
                .rejected_unadmitted_connections
                .load(std::sync::atomic::Ordering::Relaxed),
            frames_acked: self.counters.frames_acked.load(std::sync::atomic::Ordering::Relaxed),
            heartbeats_received: self.counters.heartbeats_received.load(std::sync::atomic::Ordering::Relaxed),
            streams_rejected: self.counters.streams_rejected.load(std::sync::atomic::Ordering::Relaxed),
        }
    }

    pub async fn received_requests(&self) -> Vec<ReceivedRequest> {
        self.received_requests.lock().await.clone()
    }

    pub async fn received_heartbeats(&self) -> Vec<HeartbeatLivenessFrame> {
        self.received_heartbeats.lock().await.clone()
    }

    pub async fn shutdown(self) {
        let _sent = self.shutdown_tx.send(true);
        let _joined = self.task.await;
    }
}

/// Lock order: `peer_gates`, `received_requests`, and `received_heartbeats` are independent leaf
/// mutexes and are never acquired simultaneously.
#[derive(Clone)]
pub(super) struct PumpContext {
    pub(super) policy: AdmissionPolicy,
    pub(super) max_frame_bytes: u64,
    pub(super) io_timeout: std::time::Duration,
    pub(super) max_per_peer_inflight: usize,
    pub(super) op_semaphore: std::sync::Arc<tokio::sync::Semaphore>,
    pub(super) peer_gates: std::sync::Arc<
        tokio::sync::Mutex<std::collections::BTreeMap<iroh::EndpointId, std::sync::Arc<tokio::sync::Semaphore>>>,
    >,
    pub(super) counters: std::sync::Arc<Counters>,
    pub(super) received_requests: std::sync::Arc<tokio::sync::Mutex<Vec<ReceivedRequest>>>,
    pub(super) received_heartbeats: std::sync::Arc<tokio::sync::Mutex<Vec<HeartbeatLivenessFrame>>>,
    pub(super) fault_mode: FaultMode,
}

impl IrohPeerMesh {
    /// Spawns a bounded concurrent acceptor on this endpoint enforcing `max_ingress_connections`,
    /// `max_ingress_inflight_ops`, and per-peer in-flight isolation via `Semaphore`.
    pub fn spawn_bounded_ingress(&self, fault_mode: FaultMode) -> AcceptorHandle {
        let max_conns = usize::try_from(self.config.max_ingress_connections.get()).unwrap_or(1);
        let max_ops = usize::try_from(self.config.max_ingress_inflight_ops.get()).unwrap_or(1);
        let max_per_peer = usize::try_from(self.config.max_per_peer_inflight_ops).unwrap_or(1);
        debug_assert!(max_conns > 0);
        debug_assert!(max_ops > 0);
        let conn_semaphore = std::sync::Arc::new(tokio::sync::Semaphore::new(max_conns));
        let counters = std::sync::Arc::new(Counters::default());
        let received_requests = std::sync::Arc::new(tokio::sync::Mutex::new(Vec::new()));
        let received_heartbeats = std::sync::Arc::new(tokio::sync::Mutex::new(Vec::new()));
        let ctx = PumpContext {
            policy: self.policy.clone(),
            max_frame_bytes: self.config.bounds.max_frame_bytes.get(),
            io_timeout: self.config.io_timeout,
            max_per_peer_inflight: max_per_peer,
            op_semaphore: std::sync::Arc::new(tokio::sync::Semaphore::new(max_ops)),
            peer_gates: std::sync::Arc::new(tokio::sync::Mutex::new(std::collections::BTreeMap::new())),
            counters: std::sync::Arc::clone(&counters),
            received_requests: std::sync::Arc::clone(&received_requests),
            received_heartbeats: std::sync::Arc::clone(&received_heartbeats),
            fault_mode,
        };
        let endpoint = self.endpoint.clone();
        let (shutdown_tx, mut shutdown_rx) = tokio::sync::watch::channel(false);
        let task = tokio::spawn(async move {
            let mut active = tokio::task::JoinSet::new();
            loop {
                tokio::select! {
                    _ = shutdown_rx.changed() => break,
                    incoming_opt = endpoint.accept() => {
                        let Some(incoming) = incoming_opt else { break; };
                        let Ok(conn_permit) = std::sync::Arc::clone(&conn_semaphore).try_acquire_owned() else {
                            ctx.counters.rejected_saturated_connections.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                            incoming.refuse();
                            continue;
                        };
                        let conn_ctx = ctx.clone();
                        active.spawn(async move {
                            let _permit = conn_permit;
                            server::serve_connection(incoming, conn_ctx).await;
                        });
                    }
                }
            }
            active.abort_all();
            while active.join_next().await.is_some() {}
        });
        AcceptorHandle {
            counters,
            received_requests,
            received_heartbeats,
            shutdown_tx,
            task,
        }
    }
}
