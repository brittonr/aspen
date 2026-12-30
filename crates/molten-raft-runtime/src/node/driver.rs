//! Core Raft runtime driver event loop, step orchestrator, halt fencing, and telemetry publisher.

mod apply;
mod effects;
mod envelope;
mod handlers;

use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering;

use effects::partition_effects;
use molten_raft_core::model::ReplicaEvent;
use molten_raft_core::model::ReplicaLifecycle;
use molten_raft_core::model::ReplicaRejoin;
use molten_raft_core::model::ReplicaRole;
use molten_raft_core::model::ReplicaState;
use molten_raft_core::transition::apply_replica_event;
use molten_raft_core::transition::is_cut_off_leader;
use tokio::sync::mpsc;
use tokio::sync::oneshot;

use super::RaftNodeConfig;
use super::RaftStateMachine;
use super::RuntimeError;
use super::TermFence;
use super::backend::DriverCommand;
use super::backend::PendingProposal;
use super::backend::PendingRead;
use super::backend::RaftStorageBackend;
use super::backend::RaftTransportBackend;
use super::backend::SharedTelemetry;
use super::backend::cmd_tx_seed;
use super::backend::deterministic_election_ticks;
use super::telemetry::TelemetryInput;
use super::telemetry::build_telemetry;
use crate::identity::MoltenRaftIdentity;
use crate::store::RedbRaftStore;
use crate::transport::IrohRaftTransport;
use crate::transport::TransportCounters;
use crate::wire::RuntimeFrame;

pub(super) struct RuntimeDriver<S = RedbRaftStore, T = IrohRaftTransport> {
    pub(super) config: RaftNodeConfig,
    pub(super) local_addr: SocketAddr,
    pub(super) tick_ms: u64,
    pub(super) command_schema_ref: String,
    pub(super) identity: MoltenRaftIdentity,
    pub(super) replica: ReplicaState,
    pub(super) store: S,
    pub(super) transport: T,
    pub(super) counters: Arc<TransportCounters>,
    pub(super) state_machine: Arc<dyn RaftStateMachine>,
    pub(super) payloads: BTreeMap<String, Vec<u8>>,
    /// Transient snapshot bytes held only during an in-flight snapshot create/install step
    /// and cleared immediately afterward so cold snapshot blobs never remain pinned in RAM.
    pub(super) pending_snapshot_bytes: Option<Vec<u8>>,
    pub(super) has_genesis_seed: bool,
    pub(super) seeded: bool,
    pub(super) is_bootstrap_seed: bool,
    pub(super) needs_genesis_snapshot: bool,
    pub(super) peers_known_seeded: BTreeSet<String>,
    pub(super) term_fence: Option<TermFence>,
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
    pub(super) election_timeout_ticks: u64,
    pub(super) heartbeat_ticks_elapsed: u64,
    pub(super) non_preferred_leader_ticks: u64,
    pub(super) transfer_cooldown_ticks: u64,
    pub(super) pending_proposals: BTreeMap<String, PendingProposal>,
    pub(super) pending_reads: BTreeMap<String, PendingRead>,
    pub(super) dropped_replies: u64,
    pub(super) telemetry: Arc<SharedTelemetry>,
    pub(super) isolated: Arc<AtomicBool>,
    pub(super) shutdown: Arc<AtomicBool>,
}

pub(super) fn send_reply_counted<V>(reply: oneshot::Sender<V>, value: V, dropped_replies: &mut u64) {
    if reply.send(value).is_err() {
        *dropped_replies = dropped_replies.saturating_add(1);
    }
}

impl RuntimeDriver<RedbRaftStore, IrohRaftTransport> {
    pub(super) async fn run(
        mut self,
        mut ingress_rx: mpsc::Receiver<RuntimeFrame>,
        mut cmd_rx: mpsc::Receiver<DriverCommand>,
    ) {
        let mut ticker = tokio::time::interval(self.config.tick);
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

        // If starting in rebuilding mode, kick off initial recovery query immediately.
        if matches!(self.replica.rejoin, ReplicaRejoin::Rebuilding(_)) {
            let timer_ref = self.replica.active_election_timer_ref.clone();
            self.step(ReplicaEvent::ElectionTimeout { timer_ref });
        }
        self.publish_telemetry();

        let mut shutdown_ack: Option<oneshot::Sender<()>> = None;
        loop {
            if self.shutdown.load(Ordering::Acquire) {
                break;
            }
            tokio::select! {
                _ = ticker.tick() => {
                    self.on_tick();
                }
                maybe_frame = ingress_rx.recv() => {
                    match maybe_frame {
                        Some(frame) => self.on_frame(frame),
                        None => break,
                    }
                }
                maybe_cmd = cmd_rx.recv() => {
                    match maybe_cmd {
                        Some(DriverCommand::Propose { expected_fence, request_ref, payload, reply }) => {
                            self.on_propose(expected_fence, request_ref, payload, reply);
                        }
                        Some(DriverCommand::ReadIndex { request_ref, mode, reply }) => {
                            self.on_read_index(request_ref, mode, reply);
                        }
                        Some(DriverCommand::TransferLeadership { target_id, reply }) => {
                            let res = self.on_transfer_request(target_id);
                            self.send_reply(reply, res);
                        }
                        Some(DriverCommand::Shutdown { ack }) => {
                            shutdown_ack = Some(ack);
                            break;
                        }
                        None => break,
                    }
                }
            }
            self.publish_telemetry();
        }
        self.replica.lifecycle = ReplicaLifecycle::Stopped;
        self.publish_telemetry();
        self.fail_all_pending(RuntimeError::ShuttingDown);
        self.transport.close().await;
        // Release Redb's exclusive database lock before acknowledging shutdown so
        // immediate restarts or store inspections never race `drop(self.store)`.
        drop(self.store);
        if let Some(ack) = shutdown_ack {
            send_reply_counted(ack, (), &mut self.dropped_replies);
        }
    }
}

impl<S: RaftStorageBackend, T: RaftTransportBackend> RuntimeDriver<S, T> {
    pub(super) fn halted_error(&self) -> Option<RuntimeError> {
        if let Some(ref reason) = self.storage_halted {
            return Some(RuntimeError::Storage(format!("raft storage halted: {reason}")));
        }
        if let Some(ref reason) = self.apply_halted {
            return Some(RuntimeError::Apply(format!("raft apply halted: {reason}")));
        }
        None
    }

    pub(super) fn is_halted(&self) -> bool {
        self.storage_halted.is_some() || self.apply_halted.is_some()
    }

    pub(super) fn halt_on_storage_error(&mut self, err: &RuntimeError) {
        let msg = err.to_string();
        self.storage_halted = Some(msg.clone());
        self.last_error = Some(msg);
        self.fail_all_pending(err.clone());
    }

    pub(super) fn halt_on_apply_error(&mut self, msg: String) -> RuntimeError {
        let err = RuntimeError::Apply(msg.clone());
        self.apply_halted = Some(msg.clone());
        self.last_error = Some(msg);
        err
    }

    pub(super) fn step(&mut self, event: ReplicaEvent) {
        if self.is_halted() {
            return;
        }
        let prev_role = self.replica.role;
        match apply_replica_event(&self.replica, event, &self.identity) {
            Ok(transition) => {
                // Raft §5.2/§5.4 persistence-before-send invariant:
                // Execute EVERY durability effect (`PersistHardState`, `PersistRebuildMarker`,
                // `PersistEntries`, `PersistCommit`, `PersistSnapshot`) against `transition.next`
                // BEFORE committing `self.replica = transition.next` and BEFORE executing any
                // `ReplicaEffect::Send` network frame. Any storage error aborts the step
                // immediately and fences this replica (`storage_halted`).
                let (persistence_effects, post_persist_effects) = partition_effects(transition.effects);
                if let Err(err) = self.execute_persistence_batch(&transition.next, persistence_effects) {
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
                if prev_role == ReplicaRole::Leader && self.replica.role != ReplicaRole::Leader {
                    self.peers_known_seeded.clear();
                    self.fail_pending_leadership_lost();
                }
                if !self.is_halted() {
                    self.maybe_create_snapshot();
                }
            }
            Err(error) => {
                self.last_error = Some(format!("raft transition denied: {error:?}"));
            }
        }
    }

    pub(super) fn leader_ready(&self) -> bool {
        self.replica.role == ReplicaRole::Leader
            && self.seeded
            && !self.needs_genesis_snapshot
            && !is_cut_off_leader(&self.replica)
            && self.replica.quorum_confirmed_term == Some(self.replica.current_term)
            && self.term_fence.as_ref().is_some_and(|f| f.term == self.replica.current_term)
    }

    pub(super) fn reseed_election_timeout(&mut self) {
        let salt = self
            .replica
            .election_timer_sequence
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(cmd_tx_seed(self.local_addr));
        let is_deprioritized = self.config.preferred_leader.as_deref().is_some_and(|pref| pref != self.replica.node_id);
        self.election_timeout_ticks =
            deterministic_election_ticks(&self.replica.membership.voters, salt, is_deprioritized);
    }

    pub(super) fn send_reply<V>(&mut self, reply: oneshot::Sender<V>, value: V) {
        send_reply_counted(reply, value, &mut self.dropped_replies);
    }

    pub(super) fn fail_pending_leadership_lost(&mut self) {
        let drained = std::mem::take(&mut self.pending_proposals);
        for (_, pending) in drained {
            self.send_reply(
                pending.reply,
                Err(RuntimeError::LeadershipLost {
                    term: pending.term,
                    log_index: pending.log_index,
                }),
            );
        }
        let drained_reads = std::mem::take(&mut self.pending_reads);
        for (_, pending) in drained_reads {
            self.send_reply(
                pending.reply,
                Err(RuntimeError::LeadershipLost {
                    term: pending.term,
                    log_index: self.verified_last_applied,
                }),
            );
        }
    }

    pub(super) fn fail_all_pending(&mut self, err: RuntimeError) {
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
        let next = build_telemetry(&TelemetryInput {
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
        if let Ok(mut guard) = self.telemetry.snapshot.lock() {
            *guard = next;
        }
    }
}
