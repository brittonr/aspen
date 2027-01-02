//! Tick, leadership-transfer, inbound frame, and client proposal handlers for
//! [`super::NodeDriver`].

use crate::member::backend::RaftStorageBackend;
use crate::member::backend::RaftTransportBackend;

impl<S: RaftStorageBackend, T: RaftTransportBackend> super::NodeDriver<S, T> {
    pub(in crate::member) fn on_tick(&mut self) {
        if self.is_halted() {
            return;
        }
        debug_assert!(self.election_deadline_ticks > 0);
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
            if self.ticks_since_reset >= self.election_deadline_ticks {
                self.ticks_since_reset = 0;
                self.reseed_election_timeout();
                let timer_ref = self.replica.active_election_timer_ref.clone();
                self.step(molten_raft_core::model::ReplicaEvent::ElectionTimeout { timer_ref });
            }
        }
        if self.transfer_cooldown_ticks > 0 {
            self.transfer_cooldown_ticks = self.transfer_cooldown_ticks.saturating_sub(1);
        }
        debug_assert!(self.heartbeat_ticks_elapsed < crate::member::HEARTBEAT_TICKS);
    }

    pub(super) fn maybe_transfer_to_preferred(&mut self) {
        let Some(preferred) = self.config.preferred_leader.clone() else {
            return;
        };
        debug_assert!(!preferred.is_empty());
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
        debug_assert_ne!(preferred, self.replica.node_id);
        if self.on_transfer_request(preferred).is_ok() {
            self.transfer_cooldown_ticks = crate::member::TRANSFER_COOLDOWN_TICKS;
        }
    }

    pub(in crate::member) fn on_transfer_request(&mut self, target_id: String) -> Result<(), crate::member::NodeError> {
        if let Some(err) = self.halted_error() {
            return Err(err);
        }
        if self.replica.role != molten_raft_core::model::ReplicaRole::Leader {
            return Err(crate::member::NodeError::NotLeader {
                node_id: self.replica.node_id.clone(),
                term: self.replica.current_term,
                leader_hint: self.replica.leader_id.clone(),
            });
        }
        debug_assert_eq!(self.replica.role, molten_raft_core::model::ReplicaRole::Leader);
        let transition = molten_raft_core::transition::apply_replica_event(
            &self.replica,
            molten_raft_core::model::ReplicaEvent::TransferLeadership { target_id },
            &self.identity,
        )
        .map_err(|err| crate::member::NodeError::Config(format!("transfer leadership denied: {err:?}")))?;
        let (persistence_effects, post_persist_effects) = super::dispatch::partition_effects(transition.effects);
        if let Err(err) = super::dispatch::execute_persistence_batch(self, &transition.next, persistence_effects) {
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
        debug_assert_eq!(self.replica.last_applied, self.verified_last_applied);
        Ok(())
    }

    pub(in crate::member) fn on_frame(&mut self, frame: crate::protocol::WireFrame) {
        if self.is_halted() {
            return;
        }
        debug_assert!(!frame.envelope.from.is_empty());
        if frame.sender_seeded {
            self.peers_known_seeded.insert(frame.envelope.from.clone());
        }

        if !self.seeded {
            if !self.try_install_genesis_seed(&frame) {
                return;
            }
            if !self.seeded && is_blocked_while_unseeded(&frame) {
                return;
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
        debug_assert!(self.pending_snapshot_bytes.is_none());
        let is_transitioned_to_candidate = before_role == molten_raft_core::model::ReplicaRole::Follower
            && self.replica.role == molten_raft_core::model::ReplicaRole::Candidate;
        if is_timeout_now && is_transitioned_to_candidate && self.replica.current_term > before_term {
            self.transfers_accepted = self.transfers_accepted.saturating_add(1);
        }
    }

    fn try_install_genesis_seed(&mut self, frame: &crate::protocol::WireFrame) -> bool {
        let Some(seed) = &frame.genesis_seed else {
            return true;
        };
        let frame_term = match &frame.envelope.message {
            molten_raft_core::model::Message::AppendEntries { term, .. }
            | molten_raft_core::model::Message::InstallSnapshot { term, .. } => *term,
            molten_raft_core::model::Message::RecoveryQuery { .. }
            | molten_raft_core::model::Message::RecoveryReport { .. }
            | molten_raft_core::model::Message::RequestVote { .. }
            | molten_raft_core::model::Message::VoteResponse { .. }
            | molten_raft_core::model::Message::PreVote { .. }
            | molten_raft_core::model::Message::PreVoteResponse { .. }
            | molten_raft_core::model::Message::AppendResponse { .. }
            | molten_raft_core::model::Message::ReadProbe { .. }
            | molten_raft_core::model::Message::ReadAcknowledgement { .. }
            | molten_raft_core::model::Message::SnapshotResponse { .. }
            | molten_raft_core::model::Message::RebuildRequired { .. }
            | molten_raft_core::model::Message::TimeoutNow { .. } => 0,
        };
        if frame_term < self.replica.current_term {
            return true;
        }
        debug_assert!(frame_term >= self.replica.current_term);
        if let Err(err) = self.state_machine.install_snapshot(
            molten_raft_core::model::LogPosition {
                index: seed.snapshot_index,
                term: seed.snapshot_term,
            },
            &seed.bytes,
        ) {
            self.last_error = Some(format!("genesis seed install failed: {err}"));
            return false;
        }
        let hard = super::envelope::hard_state_snapshot(
            self,
            self.replica.current_term,
            self.replica.voted_for.clone(),
            matches!(self.replica.rejoin, molten_raft_core::model::ReplicaRejoin::Recovering(_)),
        );
        if let Err(err) = self.store.save_genesis_seed(seed, &hard) {
            self.halt_on_storage_error(&err);
            return false;
        }
        self.seeded = true;
        self.snapshots_installed = self.snapshots_installed.saturating_add(1);
        self.has_genesis_seed = true;
        debug_assert!(self.seeded && self.has_genesis_seed);
        true
    }
}

fn is_blocked_while_unseeded(frame: &crate::protocol::WireFrame) -> bool {
    match &frame.envelope.message {
        molten_raft_core::model::Message::PreVote { .. } | molten_raft_core::model::Message::RequestVote { .. } => {
            // Refuse voting for unseeded candidates before genesis bootstrap completes.
            !frame.sender_seeded && !frame.bootstrap_seed
        }
        molten_raft_core::model::Message::AppendEntries { entries, .. } => {
            // Never accept or apply client commands onto an unseeded state machine.
            entries.iter().any(|entry| !entry.is_leader_noop())
        }
        molten_raft_core::model::Message::InstallSnapshot { .. }
        | molten_raft_core::model::Message::RecoveryQuery { .. }
        | molten_raft_core::model::Message::RecoveryReport { .. }
        | molten_raft_core::model::Message::VoteResponse { .. }
        | molten_raft_core::model::Message::PreVoteResponse { .. }
        | molten_raft_core::model::Message::AppendResponse { .. }
        | molten_raft_core::model::Message::ReadProbe { .. }
        | molten_raft_core::model::Message::ReadAcknowledgement { .. }
        | molten_raft_core::model::Message::SnapshotResponse { .. }
        | molten_raft_core::model::Message::RebuildRequired { .. }
        | molten_raft_core::model::Message::TimeoutNow { .. } => false,
    }
}
