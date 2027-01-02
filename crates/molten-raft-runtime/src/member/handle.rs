//! Public [`ConsensusNode`] handle lifecycle, proposal submission, leadership transfer, and
//! shutdown.

use super::RaftStateMachine;

/// Whether a voter's peer network is connected or partition-isolated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum NetworkIsolation {
    Connected,
    Isolated,
}

/// Expected leader term and fencing token gating [`ConsensusNode::propose_fenced`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FenceExpectation {
    pub term: u64,
    pub fence: u64,
}

/// Handle to a running Aspen Iroh + Redb Raft voter.
pub struct ConsensusNode {
    local_addr: std::net::SocketAddr,
    cmd_tx: tokio::sync::mpsc::Sender<super::backend::DriverCommand>,
    telemetry: std::sync::Arc<super::backend::SharedTelemetry>,
    isolated: std::sync::Arc<std::sync::atomic::AtomicBool>,
    shutdown: std::sync::Arc<std::sync::atomic::AtomicBool>,
    driver_task: std::sync::Mutex<Option<tokio::task::JoinHandle<()>>>,
}

impl std::fmt::Debug for ConsensusNode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ConsensusNode").field("local_addr", &self.local_addr).finish()
    }
}

impl ConsensusNode {
    /// Start a live Raft voter backed by `molten-raft-core`, Redb, and Iroh QUIC.
    pub async fn start(
        config: super::ConsensusNodeConfig,
        state_machine: std::sync::Arc<dyn RaftStateMachine>,
    ) -> Result<Self, super::NodeError> {
        let recovered = super::recovery::boot::recover_startup_state(&config, &state_machine)?;
        let isolated = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let shutdown = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));

        let (transport, ingress_rx) =
            crate::network::IrohPeerTransport::bind_with_relay_policy(crate::network::PeerTransportBindConfig {
                node_id: &config.node_id,
                bind_addr: config.listen_addr,
                peer_addrs: &config.peers,
                key: config.key.clone(),
                relay_policy: &config.relay_policy,
                pool_limits: crate::network::PeerPoolLimits::default(),
                isolated: std::sync::Arc::clone(&isolated),
                shutdown: std::sync::Arc::clone(&shutdown),
            })
            .await?;

        let (driver, telemetry, local_addr) = super::backend::build_driver(super::backend::DriverBuildInput {
            config,
            recovered,
            transport,
            state_machine,
            isolated: std::sync::Arc::clone(&isolated),
            shutdown: std::sync::Arc::clone(&shutdown),
        })?;

        let (cmd_tx, cmd_rx) = tokio::sync::mpsc::channel(super::COMMAND_CHANNEL_CAPACITY);
        let driver_task = tokio::spawn(super::looping::run_driver(driver, ingress_rx, cmd_rx));
        debug_assert!(!isolated.load(std::sync::atomic::Ordering::Acquire));
        debug_assert!(!shutdown.load(std::sync::atomic::Ordering::Acquire));

        Ok(Self {
            local_addr,
            cmd_tx,
            telemetry,
            isolated,
            shutdown,
            driver_task: std::sync::Mutex::new(Some(driver_task)),
        })
    }

    /// Bound UDP socket address of this voter's Iroh endpoint.
    #[must_use]
    pub const fn local_addr(&self) -> std::net::SocketAddr {
        self.local_addr
    }

    /// Snapshot of current consensus and transport telemetry.
    #[must_use]
    pub fn telemetry(&self) -> super::NodeTelemetry {
        self.telemetry
            .snapshot
            .lock()
            .map(|guard| guard.clone())
            .unwrap_or_else(|poisoned| poisoned.into_inner().clone())
    }

    /// Propose a command payload through Raft and await quorum commit + local apply.
    pub async fn propose(
        &self,
        request_ref: String,
        payload: Vec<u8>,
        timeout: std::time::Duration,
    ) -> Result<super::CommitOutcome, super::NodeError> {
        self.propose_inner(None, request_ref, payload, timeout).await
    }

    /// Propose a command payload gated atomically on `(expected.term, expected.fence)`.
    pub async fn propose_fenced(
        &self,
        expected: FenceExpectation,
        request_ref: String,
        payload: Vec<u8>,
        timeout: std::time::Duration,
    ) -> Result<super::CommitOutcome, super::NodeError> {
        self.propose_inner(Some((expected.term, expected.fence)), request_ref, payload, timeout).await
    }

    async fn propose_inner(
        &self,
        expected_fence: Option<(u64, u64)>,
        request_ref: String,
        payload: Vec<u8>,
        timeout: std::time::Duration,
    ) -> Result<super::CommitOutcome, super::NodeError> {
        let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
        self.cmd_tx
            .send(super::backend::DriverCommand::Propose {
                expected_fence,
                request_ref,
                payload,
                reply: reply_tx,
            })
            .await
            .map_err(|_| super::NodeError::ShuttingDown)?;
        tokio::time::timeout(timeout, reply_rx)
            .await
            .map_err(|_| super::NodeError::Timeout("timed out waiting for Raft commit".to_owned()))?
            .map_err(|_| super::NodeError::ShuttingDown)?
    }

    /// Execute a Raft read barrier (`ReadMode::Linearizable` or `ReadMode::LocalStale`).
    ///
    /// Explicitly denies `ReadMode::Lease` fail-closed without inventing clock/timing assumptions.
    // r[impl molten.coordination.replicated_raft_backend]
    pub async fn read_index(
        &self,
        request_ref: String,
        mode: molten_raft_core::model::ReadMode,
        timeout: std::time::Duration,
    ) -> Result<super::ReadBarrierOutcome, super::NodeError> {
        if mode == molten_raft_core::model::ReadMode::Lease {
            return Err(super::NodeError::UnsupportedReadMode {
                mode,
                reason: "ReadMode::Lease is denied fail-closed without admitted clock/timing assumptions".to_owned(),
            });
        }
        debug_assert_ne!(mode, molten_raft_core::model::ReadMode::Lease);
        debug_assert!(!request_ref.is_empty());
        let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
        self.cmd_tx
            .send(super::backend::DriverCommand::ReadIndex {
                request_ref,
                mode,
                reply: reply_tx,
            })
            .await
            .map_err(|_| super::NodeError::ShuttingDown)?;
        tokio::time::timeout(timeout, reply_rx)
            .await
            .map_err(|_| super::NodeError::Timeout("timed out waiting for Raft read barrier".to_owned()))?
            .map_err(|_| super::NodeError::ShuttingDown)?
    }

    /// Request a Raft §3.10 leadership transfer to `target_id`.
    pub async fn transfer_leadership(&self, target_id: String) -> Result<(), super::NodeError> {
        let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
        self.cmd_tx
            .send(super::backend::DriverCommand::TransferLeadership {
                target_id,
                reply: reply_tx,
            })
            .await
            .map_err(|_| super::NodeError::ShuttingDown)?;
        reply_rx.await.map_err(|_| super::NodeError::ShuttingDown)?
    }

    /// Isolate or reconnect this voter's peer network (for partition testing).
    pub fn set_isolated(&self, isolation: NetworkIsolation) {
        self.isolated
            .store(matches!(isolation, NetworkIsolation::Isolated), std::sync::atomic::Ordering::Release);
    }

    /// Stop the voter gracefully and wait until its Iroh endpoint has closed and released its port.
    pub async fn shutdown(&self) {
        self.shutdown.store(true, std::sync::atomic::Ordering::Release);
        let (ack_tx, ack_rx) = tokio::sync::oneshot::channel();
        let is_ack_timed_out =
            if self.cmd_tx.send(super::backend::DriverCommand::Shutdown { ack: ack_tx }).await.is_ok() {
                tokio::time::timeout(std::time::Duration::from_secs(5), ack_rx).await.is_err()
            } else {
                false
            };
        let handle = self.driver_task.lock().ok().and_then(|mut guard| guard.take());
        if let Some(mut handle) = handle {
            let join_res = if is_ack_timed_out {
                handle.abort();
                handle.await
            } else {
                match tokio::time::timeout(std::time::Duration::from_secs(5), &mut handle).await {
                    Ok(res) => res,
                    Err(_) => {
                        handle.abort();
                        handle.await
                    }
                }
            };
            if let Err(err) = join_res
                && !err.is_cancelled()
                && let Ok(mut guard) = self.telemetry.snapshot.lock()
            {
                guard.last_error = Some(format!("raft driver task join failed during shutdown: {err}"));
            }
        }
        debug_assert!(self.shutdown.load(std::sync::atomic::Ordering::Acquire));
        debug_assert!(self.driver_task.lock().map(|g| g.is_none()).unwrap_or(true));
    }
}
