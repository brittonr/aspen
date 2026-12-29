//! Tick, leadership-transfer, inbound frame, and client proposal handlers for
//! [`super::RuntimeDriver`].

use molten_raft_core::model::Message;
use molten_raft_core::model::ReadMode;
use molten_raft_core::model::ReplicaEffect;
use molten_raft_core::model::ReplicaEvent;
use molten_raft_core::model::ReplicaRejoin;
use molten_raft_core::model::ReplicaRole;
use molten_raft_core::transition::apply_replica_event;
use molten_raft_core::transition::is_cut_off_leader;
use tokio::sync::oneshot;

use super::RuntimeDriver;
use super::effects::partition_effects;
use crate::identity::content_ref_bytes;
use crate::node::BootstrapMode;
use crate::node::CommitOutcome;
use crate::node::ELECTION_MIN_TICKS;
use crate::node::HEARTBEAT_TICKS;
use crate::node::ReadBarrierOutcome;
use crate::node::RuntimeError;
use crate::node::TRANSFER_COOLDOWN_TICKS;
use crate::node::TRANSFER_STABILIZE_TICKS;
use crate::node::backend::PendingProposal;
use crate::node::backend::PendingRead;
use crate::node::backend::RaftStorageBackend;
use crate::node::backend::RaftTransportBackend;
use crate::wire::RuntimeFrame;

impl<S: RaftStorageBackend, T: RaftTransportBackend> RuntimeDriver<S, T> {
    pub(in crate::node) fn on_tick(&mut self) {
        if self.is_halted() {
            return;
        }
        if self.replica.role == ReplicaRole::Leader {
            self.heartbeat_ticks_elapsed = self.heartbeat_ticks_elapsed.saturating_add(1);
            if self.heartbeat_ticks_elapsed >= HEARTBEAT_TICKS {
                self.heartbeat_ticks_elapsed = 0;
                self.step(ReplicaEvent::HeartbeatTimeout);
            }
            self.maybe_transfer_to_preferred();
        } else {
            self.non_preferred_leader_ticks = 0;
            if !self.seeded {
                // Unseeded genesis followers must NEVER start an election before the bootstrap seed arrives.
                return;
            }
            self.ticks_since_reset = self.ticks_since_reset.saturating_add(1);
            if self.ticks_since_reset == ELECTION_MIN_TICKS && self.replica.is_leader_contact_fresh {
                self.step(ReplicaEvent::LeaderContactLapsed);
            }
            if self.ticks_since_reset >= self.election_timeout_ticks {
                self.ticks_since_reset = 0;
                self.reseed_election_timeout();
                let timer_ref = self.replica.active_election_timer_ref.clone();
                self.step(ReplicaEvent::ElectionTimeout { timer_ref });
            }
        }
        if self.transfer_cooldown_ticks > 0 {
            self.transfer_cooldown_ticks = self.transfer_cooldown_ticks.saturating_sub(1);
        }
    }

    pub(super) fn maybe_transfer_to_preferred(&mut self) {
        let Some(preferred) = self.config.preferred_leader.clone() else {
            return;
        };
        if preferred == self.replica.node_id || !self.leader_ready() {
            self.non_preferred_leader_ticks = 0;
            return;
        }
        if matches!(self.config.bootstrap_mode, BootstrapMode::GenesisSeed { .. })
            && !self.peers_known_seeded.contains(&preferred)
        {
            self.non_preferred_leader_ticks = 0;
            return;
        }
        self.non_preferred_leader_ticks = self.non_preferred_leader_ticks.saturating_add(1);
        if self.non_preferred_leader_ticks < TRANSFER_STABILIZE_TICKS || self.transfer_cooldown_ticks > 0 {
            return;
        }
        if self.on_transfer_request(preferred).is_ok() {
            self.transfer_cooldown_ticks = TRANSFER_COOLDOWN_TICKS;
        }
    }

    pub(in crate::node) fn on_transfer_request(&mut self, target_id: String) -> Result<(), RuntimeError> {
        if let Some(err) = self.halted_error() {
            return Err(err);
        }
        if self.replica.role != ReplicaRole::Leader {
            return Err(RuntimeError::NotLeader {
                node_id: self.replica.node_id.clone(),
                term: self.replica.current_term,
                leader_hint: self.replica.leader_id.clone(),
            });
        }
        let transition =
            apply_replica_event(&self.replica, ReplicaEvent::TransferLeadership { target_id }, &self.identity)
                .map_err(|err| RuntimeError::Config(format!("transfer leadership denied: {err:?}")))?;
        let (persistence_effects, post_persist_effects) = partition_effects(transition.effects);
        if let Err(err) = self.execute_persistence_batch(&transition.next, persistence_effects) {
            self.halt_on_storage_error(&err);
            return Err(err);
        }
        self.replica = transition.next;
        self.replica.last_applied = self.verified_last_applied;
        for effect in post_persist_effects {
            if let ReplicaEffect::Send { ref envelope } = effect
                && matches!(envelope.message, Message::TimeoutNow { .. })
            {
                self.transfers_sent = self.transfers_sent.saturating_add(1);
            }
            self.execute_post_persist_effect(effect);
            if self.is_halted() {
                break;
            }
        }
        Ok(())
    }

    pub(in crate::node) fn on_frame(&mut self, frame: RuntimeFrame) {
        if self.is_halted() {
            return;
        }
        if frame.sender_seeded {
            self.peers_known_seeded.insert(frame.envelope.from.clone());
        }

        if !self.seeded {
            if let Some(seed) = &frame.genesis_seed {
                let frame_term = match &frame.envelope.message {
                    Message::AppendEntries { term, .. } | Message::InstallSnapshot { term, .. } => *term,
                    _ => 0,
                };
                if frame_term >= self.replica.current_term {
                    match self.state_machine.install_snapshot(seed.snapshot_index, seed.snapshot_term, &seed.bytes) {
                        Ok(()) => {
                            let hard = self.hard_state_snapshot(
                                self.replica.current_term,
                                self.replica.voted_for.clone(),
                                matches!(self.replica.rejoin, ReplicaRejoin::Recovering(_)),
                            );
                            if let Err(err) = self.store.save_genesis_seed(seed, &hard) {
                                self.halt_on_storage_error(&err);
                                return;
                            }
                            self.seeded = true;
                            self.snapshots_installed = self.snapshots_installed.saturating_add(1);
                            self.has_genesis_seed = true;
                        }
                        Err(err) => {
                            self.last_error = Some(format!("genesis seed install failed: {err}"));
                            return;
                        }
                    }
                }
            }
            if !self.seeded {
                match &frame.envelope.message {
                    Message::PreVote { .. } | Message::RequestVote { .. }
                        if !frame.sender_seeded && !frame.bootstrap_seed =>
                    {
                        // Refuse voting for unseeded candidates before genesis bootstrap completes.
                        return;
                    }
                    Message::AppendEntries { entries, .. } if entries.iter().any(|entry| !entry.is_leader_noop()) => {
                        // Never accept or apply client commands onto an unseeded state machine.
                        return;
                    }
                    _ => {}
                }
            }
        }

        for (command_ref, bytes) in frame.command_payloads {
            self.payloads.insert(command_ref, bytes);
        }
        if let Some(bytes) = frame.snapshot_bytes {
            self.pending_snapshot_bytes = Some(bytes);
        }
        let is_timeout_now = matches!(frame.envelope.message, Message::TimeoutNow { .. });
        let before_role = self.replica.role;
        let before_term = self.replica.current_term;
        self.step(ReplicaEvent::Message {
            envelope: frame.envelope,
        });
        self.pending_snapshot_bytes = None;
        if is_timeout_now
            && before_role == ReplicaRole::Follower
            && self.replica.role == ReplicaRole::Candidate
            && self.replica.current_term > before_term
        {
            self.transfers_accepted = self.transfers_accepted.saturating_add(1);
        }
    }

    pub(in crate::node) fn on_propose(
        &mut self,
        expected_fence: Option<(u64, u64)>,
        request_ref: String,
        payload: Vec<u8>,
        reply: oneshot::Sender<Result<CommitOutcome, RuntimeError>>,
    ) {
        if let Some(err) = self.halted_error() {
            self.send_reply(reply, Err(err));
            return;
        }
        if self.replica.role != ReplicaRole::Leader {
            let err = RuntimeError::NotLeader {
                node_id: self.replica.node_id.clone(),
                term: self.replica.current_term,
                leader_hint: self.replica.leader_id.clone(),
            };
            self.send_reply(reply, Err(err));
            return;
        }
        if !self.seeded
            || self.needs_genesis_snapshot
            || self.replica.quorum_confirmed_term != Some(self.replica.current_term)
        {
            let err = RuntimeError::LeaderNotReady {
                term: self.replica.current_term,
            };
            self.send_reply(reply, Err(err));
            return;
        }
        let Some(active_fence) = self.term_fence.as_ref().filter(|f| f.term == self.replica.current_term) else {
            let err = RuntimeError::LeaderNotReady {
                term: self.replica.current_term,
            };
            self.send_reply(reply, Err(err));
            return;
        };
        if is_cut_off_leader(&self.replica) {
            let err = RuntimeError::QuorumUnavailable {
                term: self.replica.current_term,
            };
            self.send_reply(reply, Err(err));
            return;
        }
        if let Some((exp_term, exp_token)) = expected_fence {
            if exp_token < active_fence.token || exp_term < active_fence.term {
                let err = RuntimeError::StaleFence {
                    presented: exp_token,
                    current: active_fence.token,
                };
                self.send_reply(reply, Err(err));
                return;
            }
            if exp_token > active_fence.token || exp_term > active_fence.term {
                let err = RuntimeError::UnknownFence {
                    presented: exp_token,
                    current: active_fence.token,
                };
                self.send_reply(reply, Err(err));
                return;
            }
        }
        let next_index = self
            .replica
            .log
            .last()
            .map(|e| e.index)
            .or_else(|| self.replica.snapshot.as_ref().map(|s| s.last_included_index))
            .unwrap_or(0)
            .saturating_add(1);
        let command_ref = content_ref_bytes(&payload);
        self.payloads.insert(command_ref.clone(), payload);
        self.pending_proposals.insert(request_ref.clone(), PendingProposal {
            term: self.replica.current_term,
            log_index: next_index,
            reply,
        });
        self.step(ReplicaEvent::Propose {
            request_ref,
            command_ref,
            command_schema_ref: self.command_schema_ref.clone(),
        });
    }

    pub(in crate::node) fn on_read_index(
        &mut self,
        request_ref: String,
        mode: ReadMode,
        reply: oneshot::Sender<Result<ReadBarrierOutcome, RuntimeError>>,
    ) {
        if let Some(err) = self.halted_error() {
            self.send_reply(reply, Err(err));
            return;
        }
        if mode == ReadMode::Lease {
            self.send_reply(
                reply,
                Err(RuntimeError::UnsupportedReadMode {
                    mode,
                    reason: "ReadMode::Lease is denied fail-closed without admitted clock/timing assumptions"
                        .to_owned(),
                }),
            );
            return;
        }
        if mode == ReadMode::Linearizable {
            if self.replica.role != ReplicaRole::Leader {
                let err = RuntimeError::NotLeader {
                    node_id: self.replica.node_id.clone(),
                    term: self.replica.current_term,
                    leader_hint: self.replica.leader_id.clone(),
                };
                self.send_reply(reply, Err(err));
                return;
            }
            if !self.seeded
                || self.needs_genesis_snapshot
                || self.replica.quorum_confirmed_term != Some(self.replica.current_term)
            {
                let err = RuntimeError::LeaderNotReady {
                    term: self.replica.current_term,
                };
                self.send_reply(reply, Err(err));
                return;
            }
            if is_cut_off_leader(&self.replica) {
                let err = RuntimeError::QuorumUnavailable {
                    term: self.replica.current_term,
                };
                self.send_reply(reply, Err(err));
                return;
            }
        }
        self.pending_reads.insert(request_ref.clone(), PendingRead {
            term: self.replica.current_term,
            reply,
        });
        self.step(ReplicaEvent::Read { request_ref, mode });
    }
}
