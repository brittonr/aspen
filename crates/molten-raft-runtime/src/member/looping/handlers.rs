//! Tick, leadership-transfer, inbound frame, and client proposal handlers for
//! [`super::RuntimeDriver`].

use crate::member::backend::RaftStorageBackend;
use crate::member::backend::RaftTransportBackend;

impl<S: RaftStorageBackend, T: RaftTransportBackend> super::RuntimeDriver<S, T> {
    pub(in crate::member) fn on_tick(&mut self) {
        if self.is_halted() {
            return;
        }
        if self.replica.role == molten_raft_core::model::ReplicaRole::Leader {
            self.heartbeat_ticks_elapsed = self.heartbeat_ticks_elapsed.saturating_add(1);
            if self.heartbeat_ticks_elapsed >= crate::member::HEARTBEAT_TICKS {
                self.heartbeat_ticks_elapsed = 0;
                self.step(molten_raft_core::model::ReplicaEvent::HeartbeatTimeout);
            }
            self.maybe_transfer_to_preferred();
        } else {
            self.non_preferred_leader_ticks = 0;
            if !self.seeded {
                // Unseeded genesis followers must NEVER start an election before the bootstrap seed arrives.
                return;
            }
            self.ticks_since_reset = self.ticks_since_reset.saturating_add(1);
            if self.ticks_since_reset == crate::member::ELECTION_MIN_TICKS && self.replica.is_leader_contact_fresh {
                self.step(molten_raft_core::model::ReplicaEvent::LeaderContactLapsed);
            }
            if self.ticks_since_reset >= self.election_timeout_ticks {
                self.ticks_since_reset = 0;
                self.reseed_election_timeout();
                let timer_ref = self.replica.active_election_timer_ref.clone();
                self.step(molten_raft_core::model::ReplicaEvent::ElectionTimeout { timer_ref });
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
        if matches!(self.config.bootstrap_mode, crate::member::BootstrapMode::GenesisSeed { .. })
            && !self.peers_known_seeded.contains(&preferred)
        {
            self.non_preferred_leader_ticks = 0;
            return;
        }
        self.non_preferred_leader_ticks = self.non_preferred_leader_ticks.saturating_add(1);
        if self.non_preferred_leader_ticks < crate::member::TRANSFER_STABILIZE_TICKS || self.transfer_cooldown_ticks > 0
        {
            return;
        }
        if self.on_transfer_request(preferred).is_ok() {
            self.transfer_cooldown_ticks = crate::member::TRANSFER_COOLDOWN_TICKS;
        }
    }

    pub(in crate::member) fn on_transfer_request(
        &mut self,
        target_id: String,
    ) -> Result<(), crate::member::RuntimeError> {
        if let Some(err) = self.halted_error() {
            return Err(err);
        }
        if self.replica.role != molten_raft_core::model::ReplicaRole::Leader {
            return Err(crate::member::RuntimeError::NotLeader {
                node_id: self.replica.node_id.clone(),
                term: self.replica.current_term,
                leader_hint: self.replica.leader_id.clone(),
            });
        }
        let transition = molten_raft_core::transition::apply_replica_event(
            &self.replica,
            molten_raft_core::model::ReplicaEvent::TransferLeadership { target_id },
            &self.identity,
        )
        .map_err(|err| crate::member::RuntimeError::Config(format!("transfer leadership denied: {err:?}")))?;
        let (persistence_effects, post_persist_effects) = super::dispatch::partition_effects(transition.effects);
        if let Err(err) = self.execute_persistence_batch(&transition.next, persistence_effects) {
            self.halt_on_storage_error(&err);
            return Err(err);
        }
        self.replica = transition.next;
        self.replica.last_applied = self.verified_last_applied;
        for effect in post_persist_effects {
            if let molten_raft_core::model::ReplicaEffect::Send { ref envelope } = effect
                && matches!(envelope.message, molten_raft_core::model::Message::TimeoutNow { .. })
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

    pub(in crate::member) fn on_frame(&mut self, frame: crate::protocol::RuntimeFrame) {
        if self.is_halted() {
            return;
        }
        if frame.sender_seeded {
            self.peers_known_seeded.insert(frame.envelope.from.clone());
        }

        if !self.seeded {
            if let Some(seed) = &frame.genesis_seed {
                let frame_term = match &frame.envelope.message {
                    molten_raft_core::model::Message::AppendEntries { term, .. }
                    | molten_raft_core::model::Message::InstallSnapshot { term, .. } => *term,
                    _ => 0,
                };
                if frame_term >= self.replica.current_term {
                    match self.state_machine.install_snapshot(seed.snapshot_index, seed.snapshot_term, &seed.bytes) {
                        Ok(()) => {
                            let hard = self.hard_state_snapshot(
                                self.replica.current_term,
                                self.replica.voted_for.clone(),
                                matches!(self.replica.rejoin, molten_raft_core::model::ReplicaRejoin::Recovering(_)),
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
                    molten_raft_core::model::Message::PreVote { .. }
                    | molten_raft_core::model::Message::RequestVote { .. }
                        if !frame.sender_seeded && !frame.bootstrap_seed =>
                    {
                        // Refuse voting for unseeded candidates before genesis bootstrap completes.
                        return;
                    }
                    molten_raft_core::model::Message::AppendEntries { entries, .. }
                        if entries.iter().any(|entry| !entry.is_leader_noop()) =>
                    {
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
        let is_timeout_now = matches!(frame.envelope.message, molten_raft_core::model::Message::TimeoutNow { .. });
        let before_role = self.replica.role;
        let before_term = self.replica.current_term;
        self.step(molten_raft_core::model::ReplicaEvent::Message {
            envelope: frame.envelope,
        });
        self.pending_snapshot_bytes = None;
        if is_timeout_now
            && before_role == molten_raft_core::model::ReplicaRole::Follower
            && self.replica.role == molten_raft_core::model::ReplicaRole::Candidate
            && self.replica.current_term > before_term
        {
            self.transfers_accepted = self.transfers_accepted.saturating_add(1);
        }
    }

    pub(in crate::member) fn on_propose(
        &mut self,
        expected_fence: Option<(u64, u64)>,
        request_ref: String,
        payload: Vec<u8>,
        reply: tokio::sync::oneshot::Sender<Result<crate::member::CommitOutcome, crate::member::RuntimeError>>,
    ) {
        if let Some(err) = self.halted_error() {
            self.send_reply(reply, Err(err));
            return;
        }
        if self.replica.role != molten_raft_core::model::ReplicaRole::Leader {
            let err = crate::member::RuntimeError::NotLeader {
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
            let err = crate::member::RuntimeError::LeaderNotReady {
                term: self.replica.current_term,
            };
            self.send_reply(reply, Err(err));
            return;
        }
        let Some(active_fence) = self.term_fence.as_ref().filter(|f| f.term == self.replica.current_term) else {
            let err = crate::member::RuntimeError::LeaderNotReady {
                term: self.replica.current_term,
            };
            self.send_reply(reply, Err(err));
            return;
        };
        if molten_raft_core::transition::is_cut_off_leader(&self.replica) {
            let err = crate::member::RuntimeError::QuorumUnavailable {
                term: self.replica.current_term,
            };
            self.send_reply(reply, Err(err));
            return;
        }
        if let Some((exp_term, exp_token)) = expected_fence {
            if exp_token < active_fence.token || exp_term < active_fence.term {
                let err = crate::member::RuntimeError::StaleFence {
                    presented: exp_token,
                    current: active_fence.token,
                };
                self.send_reply(reply, Err(err));
                return;
            }
            if exp_token > active_fence.token || exp_term > active_fence.term {
                let err = crate::member::RuntimeError::UnknownFence {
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
        let command_ref = crate::naming::content_ref_bytes(&payload);
        self.payloads.insert(command_ref.clone(), payload);
        self.pending_proposals.insert(request_ref.clone(), crate::member::backend::PendingProposal {
            term: self.replica.current_term,
            log_index: next_index,
            reply,
        });
        self.step(molten_raft_core::model::ReplicaEvent::Propose {
            request_ref,
            command_ref,
            command_schema_ref: self.command_schema_ref.clone(),
        });
    }

    pub(in crate::member) fn on_read_index(
        &mut self,
        request_ref: String,
        mode: molten_raft_core::model::ReadMode,
        reply: tokio::sync::oneshot::Sender<Result<crate::member::ReadBarrierOutcome, crate::member::RuntimeError>>,
    ) {
        if let Some(err) = self.halted_error() {
            self.send_reply(reply, Err(err));
            return;
        }
        if mode == molten_raft_core::model::ReadMode::Lease {
            self.send_reply(
                reply,
                Err(crate::member::RuntimeError::UnsupportedReadMode {
                    mode,
                    reason: "ReadMode::Lease is denied fail-closed without admitted clock/timing assumptions"
                        .to_owned(),
                }),
            );
            return;
        }
        if mode == molten_raft_core::model::ReadMode::Linearizable {
            if self.replica.role != molten_raft_core::model::ReplicaRole::Leader {
                let err = crate::member::RuntimeError::NotLeader {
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
                let err = crate::member::RuntimeError::LeaderNotReady {
                    term: self.replica.current_term,
                };
                self.send_reply(reply, Err(err));
                return;
            }
            if molten_raft_core::transition::is_cut_off_leader(&self.replica) {
                let err = crate::member::RuntimeError::QuorumUnavailable {
                    term: self.replica.current_term,
                };
                self.send_reply(reply, Err(err));
                return;
            }
        }
        self.pending_reads.insert(request_ref.clone(), crate::member::backend::PendingRead {
            term: self.replica.current_term,
            reply,
        });
        self.step(molten_raft_core::model::ReplicaEvent::Read { request_ref, mode });
    }
}
