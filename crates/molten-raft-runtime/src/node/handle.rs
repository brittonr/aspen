//! Public [`RaftNode`] handle lifecycle, proposal submission, leadership transfer, and shutdown.

use super::RaftStateMachine;

/// Handle to a running Aspen Iroh + Redb Raft voter.
pub struct RaftNode {
    local_addr: std::net::SocketAddr,
    cmd_tx: tokio::sync::mpsc::Sender<super::backend::DriverCommand>,
    telemetry: std::sync::Arc<super::backend::SharedTelemetry>,
    isolated: std::sync::Arc<std::sync::atomic::AtomicBool>,
    shutdown: std::sync::Arc<std::sync::atomic::AtomicBool>,
    driver_task: std::sync::Mutex<Option<tokio::task::JoinHandle<()>>>,
}

impl std::fmt::Debug for RaftNode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RaftNode").field("local_addr", &self.local_addr).finish()
    }
}

impl RaftNode {
    /// Start a live Raft voter backed by `molten-raft-core`, Redb, and Iroh QUIC.
    pub async fn start(
        config: super::RaftNodeConfig,
        state_machine: std::sync::Arc<dyn RaftStateMachine>,
    ) -> Result<Self, super::RuntimeError> {
        let super::recovery::startup::RecoveredStartupState {
            voter_list,
            command_schema_ref,
            identity,
            replica,
            store,
            payloads,
            has_genesis_seed,
            seeded,
            is_bootstrap_seed,
            needs_genesis_snapshot,
            term_fence,
            highest_fencing_token,
            applied_commits,
        } = super::recovery::startup::recover_startup_state(&config, &state_machine)?;

        let isolated = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let shutdown = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));

        let (transport, ingress_rx) =
            crate::transport::IrohRaftTransport::bind_with_relay_policy(crate::transport::RaftTransportBindConfig {
                node_id: &config.node_id,
                bind_addr: config.listen_addr,
                peer_addrs: &config.peers,
                key: config.key.clone(),
                relay_policy: &config.relay_policy,
                pool_limits: crate::transport::PeerPoolLimits::default(),
                isolated: std::sync::Arc::clone(&isolated),
                shutdown: std::sync::Arc::clone(&shutdown),
            })
            .await?;
        let local_addr = transport.local_addr();
        let counters = std::sync::Arc::clone(transport.counters());

        let is_deprioritized = config.preferred_leader.as_deref().is_some_and(|pref| pref != config.node_id);
        let initial_election_ticks = super::backend::deterministic_election_ticks(
            &voter_list,
            super::backend::cmd_tx_seed(local_addr),
            is_deprioritized,
        );

        let tick_ms = u64::try_from(config.tick.as_millis())
            .map_err(|_| super::RuntimeError::Config("raft tick duration exceeds u64 milliseconds".to_owned()))?;
        let initial_telemetry = super::telemetry::build_telemetry(&super::telemetry::TelemetryInput {
            replica: &replica,
            local_addr,
            preferred_leader: config.preferred_leader.as_deref(),
            tick_ms,
            seeded,
            needs_genesis_snapshot,
            term_fence: term_fence.as_ref(),
            highest_fencing_token,
            applied_commits,
            snapshots_installed: 0,
            transfers_sent: 0,
            transfers_accepted: 0,
            counters: &counters,
            isolated: &isolated,
            last_error: None,
        });
        let telemetry = std::sync::Arc::new(super::backend::SharedTelemetry {
            snapshot: std::sync::Mutex::new(initial_telemetry),
        });

        let (cmd_tx, cmd_rx) = tokio::sync::mpsc::channel(super::COMMAND_CHANNEL_CAPACITY);
        let verified_last_applied = replica.last_applied;

        let driver = super::driver::RuntimeDriver {
            config,
            local_addr,
            tick_ms,
            command_schema_ref,
            identity,
            replica,
            store,
            transport,
            counters,
            state_machine,
            payloads,
            pending_snapshot_bytes: None,
            has_genesis_seed,
            seeded,
            is_bootstrap_seed,
            needs_genesis_snapshot,
            peers_known_seeded: std::collections::BTreeSet::new(),
            term_fence,
            highest_fencing_token,
            applied_commits,
            verified_last_applied,
            storage_halted: None,
            apply_halted: None,
            snapshots_installed: 0,
            transfers_sent: 0,
            transfers_accepted: 0,
            last_error: None,
            ticks_since_reset: 0,
            election_timeout_ticks: initial_election_ticks,
            heartbeat_ticks_elapsed: 0,
            non_preferred_leader_ticks: 0,
            transfer_cooldown_ticks: 0,
            pending_proposals: std::collections::BTreeMap::new(),
            pending_reads: std::collections::BTreeMap::new(),
            dropped_replies: 0,
            telemetry: std::sync::Arc::clone(&telemetry),
            isolated: std::sync::Arc::clone(&isolated),
            shutdown: std::sync::Arc::clone(&shutdown),
        };

        let driver_task = tokio::spawn(driver.run(ingress_rx, cmd_rx));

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
    pub fn telemetry(&self) -> super::RaftTelemetry {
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
    ) -> Result<super::CommitOutcome, super::RuntimeError> {
        self.propose_inner(None, request_ref, payload, timeout).await
    }

    /// Propose a command payload gated atomically on `(expected_term, expected_fence)`.
    pub async fn propose_fenced(
        &self,
        expected_term: u64,
        expected_fence: u64,
        request_ref: String,
        payload: Vec<u8>,
        timeout: std::time::Duration,
    ) -> Result<super::CommitOutcome, super::RuntimeError> {
        self.propose_inner(Some((expected_term, expected_fence)), request_ref, payload, timeout).await
    }

    async fn propose_inner(
        &self,
        expected_fence: Option<(u64, u64)>,
        request_ref: String,
        payload: Vec<u8>,
        timeout: std::time::Duration,
    ) -> Result<super::CommitOutcome, super::RuntimeError> {
        let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
        self.cmd_tx
            .send(super::backend::DriverCommand::Propose {
                expected_fence,
                request_ref,
                payload,
                reply: reply_tx,
            })
            .await
            .map_err(|_| super::RuntimeError::ShuttingDown)?;
        tokio::time::timeout(timeout, reply_rx)
            .await
            .map_err(|_| super::RuntimeError::Timeout("timed out waiting for Raft commit".to_owned()))?
            .map_err(|_| super::RuntimeError::ShuttingDown)?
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
    ) -> Result<super::ReadBarrierOutcome, super::RuntimeError> {
        if mode == molten_raft_core::model::ReadMode::Lease {
            return Err(super::RuntimeError::UnsupportedReadMode {
                mode,
                reason: "ReadMode::Lease is denied fail-closed without admitted clock/timing assumptions".to_owned(),
            });
        }
        let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
        self.cmd_tx
            .send(super::backend::DriverCommand::ReadIndex {
                request_ref,
                mode,
                reply: reply_tx,
            })
            .await
            .map_err(|_| super::RuntimeError::ShuttingDown)?;
        tokio::time::timeout(timeout, reply_rx)
            .await
            .map_err(|_| super::RuntimeError::Timeout("timed out waiting for Raft read barrier".to_owned()))?
            .map_err(|_| super::RuntimeError::ShuttingDown)?
    }

    /// Request a Raft §3.10 leadership transfer to `target_id`.
    pub async fn transfer_leadership(&self, target_id: String) -> Result<(), super::RuntimeError> {
        let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
        self.cmd_tx
            .send(super::backend::DriverCommand::TransferLeadership {
                target_id,
                reply: reply_tx,
            })
            .await
            .map_err(|_| super::RuntimeError::ShuttingDown)?;
        reply_rx.await.map_err(|_| super::RuntimeError::ShuttingDown)?
    }

    /// Isolate or reconnect this voter's peer network (for partition testing).
    pub fn set_isolated(&self, isolated: bool) {
        self.isolated.store(isolated, std::sync::atomic::Ordering::Release);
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
    }
}
