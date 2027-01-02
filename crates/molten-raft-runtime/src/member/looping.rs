//! Core Raft runtime driver event loop, step orchestrator, halt fencing, and telemetry publisher.

pub(super) mod apply;
mod client;
mod dispatch;
mod effects;
mod envelope;
mod handlers;

use super::RaftStateMachine;
use super::backend::RaftStorageBackend;
use super::backend::RaftTransportBackend;

pub(super) struct NodeDriver<S = crate::storage::RedbLogStore, T = crate::network::IrohPeerTransport> {
    pub(super) config: super::ConsensusNodeConfig,
    pub(super) local_addr: std::net::SocketAddr,
    pub(super) tick_ms: u64,
    pub(super) command_schema_ref: String,
    pub(super) identity: crate::naming::ClusterNodeIdentity,
    pub(super) replica: molten_raft_core::model::ReplicaState,
    pub(super) store: S,
    pub(super) transport: T,
    pub(super) counters: std::sync::Arc<crate::network::TransportCounters>,
    pub(super) state_machine: std::sync::Arc<dyn RaftStateMachine>,
    pub(super) payloads: std::collections::BTreeMap<String, Vec<u8>>,
    /// Transient snapshot bytes held only during an in-flight snapshot create/install step
    /// and cleared immediately afterward so cold snapshot blobs never remain pinned in RAM.
    pub(super) pending_snapshot_bytes: Option<Vec<u8>>,
    pub(super) has_genesis_seed: bool,
    pub(super) seeded: bool,
    pub(super) is_bootstrap_seed: bool,
    pub(super) needs_genesis_snapshot: bool,
    pub(super) peers_known_seeded: std::collections::BTreeSet<String>,
    pub(super) term_fence: Option<super::TermFence>,
    pub(super) highest_fencing_token: u64,
    pub(super) applied_commits: u64,
    /// Last log index durably and successfully applied to `state_machine` (never advances on
    /// missing payload or `state_machine.apply` error).
    pub(super) verified_last_applied: u64,
    /// Fenced halt state entered on any Raft §5.2/§5.4 persistence failure.
    pub(super) storage_halted: Option<String>,
    /// Fenced halt state entered on any committed-entry apply failure or missing payload.
    pub(super) apply_halted: Option<String>,
    pub(super) snapshots_installed: u64,
    pub(super) transfers_sent: u64,
    pub(super) transfers_accepted: u64,
    pub(super) last_error: Option<String>,
    pub(super) ticks_since_reset: u64,
    pub(super) election_deadline_ticks: u64,
    pub(super) heartbeat_ticks_elapsed: u64,
    pub(super) non_preferred_leader_ticks: u64,
    pub(super) transfer_cooldown_ticks: u64,
    pub(super) pending_proposals: std::collections::BTreeMap<String, super::backend::PendingProposal>,
    pub(super) pending_reads: std::collections::BTreeMap<String, super::backend::PendingRead>,
    pub(super) dropped_replies: u64,
    pub(super) telemetry: std::sync::Arc<super::backend::SharedTelemetry>,
    pub(super) isolated: std::sync::Arc<std::sync::atomic::AtomicBool>,
    pub(super) shutdown: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

pub(super) fn send_reply_counted<V>(reply: tokio::sync::oneshot::Sender<V>, value: V, dropped_replies: &mut u64) {
    if reply.send(value).is_err() {
        *dropped_replies = dropped_replies.saturating_add(1);
    }
}

pub(super) async fn run_driver(
    mut driver: NodeDriver<crate::storage::RedbLogStore, crate::network::IrohPeerTransport>,
    mut ingress_rx: tokio::sync::mpsc::Receiver<crate::protocol::WireFrame>,
    mut cmd_rx: tokio::sync::mpsc::Receiver<super::backend::DriverCommand>,
) {
    let mut ticker = tokio::time::interval(driver.config.tick);
    ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

    // If starting in rebuilding mode, kick off initial recovery query immediately.
    if matches!(driver.replica.rejoin, molten_raft_core::model::ReplicaRejoin::Rebuilding(_)) {
        let timer_ref = driver.replica.active_election_timer_ref.clone();
        driver.step(molten_raft_core::model::ReplicaEvent::ElectionTimeout { timer_ref });
    }
    driver.publish_telemetry();

    let mut shutdown_ack: Option<tokio::sync::oneshot::Sender<()>> = None;
    loop {
        if driver.shutdown.load(std::sync::atomic::Ordering::Acquire) {
            break;
        }
        tokio::select! {
            _ = ticker.tick() => {
                driver.on_tick();
            }
            maybe_frame = ingress_rx.recv() => {
                match maybe_frame {
                    Some(frame) => driver.on_frame(frame),
                    None => break,
                }
            }
            maybe_cmd = cmd_rx.recv() => {
                match maybe_cmd {
                    Some(super::backend::DriverCommand::Propose { expected_fence, request_ref, payload, reply }) => {
                        client::on_propose(&mut driver, expected_fence, request_ref, payload, reply);
                    }
                    Some(super::backend::DriverCommand::ReadIndex { request_ref, mode, reply }) => {
                        client::on_read_index(&mut driver, request_ref, mode, reply);
                    }
                    Some(super::backend::DriverCommand::TransferLeadership { target_id, reply }) => {
                        let res = driver.on_transfer_request(target_id);
                        driver.send_reply(reply, res);
                    }
                    Some(super::backend::DriverCommand::Shutdown { ack }) => {
                        shutdown_ack = Some(ack);
                        break;
                    }
                    None => break,
                }
            }
        }
        driver.publish_telemetry();
    }
    driver.replica.lifecycle = molten_raft_core::model::ReplicaLifecycle::Stopped;
    driver.publish_telemetry();
    driver.fail_all_pending(super::NodeError::ShuttingDown);
    driver.transport.close().await;
    // Release Redb's exclusive database lock before acknowledging shutdown so
    // immediate restarts or store inspections never race `drop(driver.store)`.
    drop(driver.store);
    debug_assert_eq!(driver.replica.lifecycle, molten_raft_core::model::ReplicaLifecycle::Stopped);
    debug_assert!(driver.pending_proposals.is_empty() && driver.pending_reads.is_empty());
    if let Some(ack) = shutdown_ack {
        send_reply_counted(ack, (), &mut driver.dropped_replies);
    }
}

impl<S: RaftStorageBackend, T: RaftTransportBackend> NodeDriver<S, T> {
    pub(super) fn halted_error(&self) -> Option<super::NodeError> {
        if let Some(ref reason) = self.storage_halted {
            return Some(super::NodeError::Storage(format!("raft storage halted: {reason}")));
        }
        if let Some(ref reason) = self.apply_halted {
            return Some(super::NodeError::Apply(format!("raft apply halted: {reason}")));
        }
        None
    }

    pub(super) fn is_halted(&self) -> bool {
        self.storage_halted.is_some() || self.apply_halted.is_some()
    }

    pub(super) fn halt_on_storage_error(&mut self, err: &super::NodeError) {
        let msg = err.to_string();
        self.storage_halted = Some(msg.clone());
        self.last_error = Some(msg);
        self.fail_all_pending(err.clone());
    }

    pub(super) fn halt_on_apply_error(&mut self, msg: String) -> super::NodeError {
        let err = super::NodeError::Apply(msg.clone());
        self.apply_halted = Some(msg.clone());
        self.last_error = Some(msg);
        err
    }

    pub(super) fn step(&mut self, event: molten_raft_core::model::ReplicaEvent) {
        if self.is_halted() {
            return;
        }
        let prev_role = self.replica.role;
        match molten_raft_core::transition::apply_replica_event(&self.replica, event, &self.identity) {
            Ok(transition) => {
                // Raft §5.2/§5.4 persistence-before-send invariant:
                // Execute EVERY durability effect (`PersistHardState`, `PersistRebuildMarker`,
                // `PersistEntries`, `PersistCommit`, `PersistSnapshot`) against `transition.next`
                // BEFORE committing `self.replica = transition.next` and BEFORE executing any
                // `ReplicaEffect::Send` network frame. Any storage error aborts the step
                // immediately and fences this replica (`storage_halted`).
                let (persistence_effects, post_persist_effects) = dispatch::partition_effects(transition.effects);
                if let Err(err) = dispatch::execute_persistence_batch(self, &transition.next, persistence_effects) {
                    self.halt_on_storage_error(&err);
                    return;
                }

                self.replica = transition.next;
                // Keep `last_applied` pinned to the last verified applied index until
                // `ApplyCommitted` / `RestoreApplicationSnapshot` actually succeeds.
                self.replica.last_applied = self.verified_last_applied;
                if let Some(fence) = &self.term_fence
                    && fence.term < self.replica.current_term
                {
                    self.term_fence = None;
                }
                for effect in post_persist_effects {
                    self.execute_post_persist_effect(effect);
                    if self.is_halted() {
                        return;
                    }
                }
                if prev_role == molten_raft_core::model::ReplicaRole::Leader
                    && self.replica.role != molten_raft_core::model::ReplicaRole::Leader
                {
                    self.peers_known_seeded.clear();
                    self.fail_pending_leadership_lost();
                }
                if !self.is_halted() {
                    apply::maybe_create_snapshot(self);
                }
                debug_assert_eq!(self.replica.last_applied, self.verified_last_applied);
                debug_assert!(self.storage_halted.is_none());
            }
            Err(error) => {
                self.last_error = Some(format!("raft transition denied: {error:?}"));
            }
        }
    }

    pub(super) fn leader_ready(&self) -> bool {
        self.replica.role == molten_raft_core::model::ReplicaRole::Leader
            && self.seeded
            && !self.needs_genesis_snapshot
            && !molten_raft_core::transition::is_cut_off_leader(&self.replica)
            && self.replica.quorum_confirmed_term == Some(self.replica.current_term)
            && self.term_fence.as_ref().is_some_and(|f| f.term == self.replica.current_term)
    }

    pub(super) fn reseed_election_timeout(&mut self) {
        let salt = self
            .replica
            .election_timer_sequence
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(super::backend::cmd_tx_seed(self.local_addr));
        let is_deprioritized = self.config.preferred_leader.as_deref().is_some_and(|pref| pref != self.replica.node_id);
        self.election_deadline_ticks =
            super::backend::deterministic_election_ticks(&self.replica.membership.voters, salt, is_deprioritized);
    }

    pub(super) fn send_reply<V>(&mut self, reply: tokio::sync::oneshot::Sender<V>, value: V) {
        send_reply_counted(reply, value, &mut self.dropped_replies);
    }

    pub(super) fn fail_pending_leadership_lost(&mut self) {
        let drained = std::mem::take(&mut self.pending_proposals);
        for (_, pending) in drained {
            self.send_reply(
                pending.reply,
                Err(super::NodeError::LeadershipLost {
                    term: pending.term,
                    log_index: pending.log_index,
                }),
            );
        }
        let drained_reads = std::mem::take(&mut self.pending_reads);
        for (_, pending) in drained_reads {
            self.send_reply(
                pending.reply,
                Err(super::NodeError::LeadershipLost {
                    term: pending.term,
                    log_index: self.verified_last_applied,
                }),
            );
        }
        debug_assert!(self.pending_proposals.is_empty());
        debug_assert!(self.pending_reads.is_empty());
    }

    pub(super) fn fail_all_pending(&mut self, err: super::NodeError) {
        let drained = std::mem::take(&mut self.pending_proposals);
        for (_, pending) in drained {
            self.send_reply(pending.reply, Err(err.clone()));
        }
        let drained_reads = std::mem::take(&mut self.pending_reads);
        for (_, pending) in drained_reads {
            self.send_reply(pending.reply, Err(err.clone()));
        }
    }

    pub(super) fn publish_telemetry(&self) {
        let next = super::metrics::build_telemetry(&super::metrics::TelemetryInput {
            replica: &self.replica,
            local_addr: self.local_addr,
            preferred_leader: self.config.preferred_leader.as_deref(),
            tick_ms: self.tick_ms,
            seeded: self.seeded,
            needs_genesis_snapshot: self.needs_genesis_snapshot,
            term_fence: self.term_fence.as_ref(),
            highest_fencing_token: self.highest_fencing_token,
            applied_commits: self.applied_commits,
            snapshots_installed: self.snapshots_installed,
            transfers_sent: self.transfers_sent,
            transfers_accepted: self.transfers_accepted,
            counters: &self.counters,
            isolated: &self.isolated,
            last_error: self.last_error.clone(),
        });
        debug_assert_eq!(next.term, self.replica.current_term);
        debug_assert_eq!(next.applied_commits, self.applied_commits);
        if let Ok(mut guard) = self.telemetry.snapshot.lock() {
            *guard = next;
        }
    }
}
