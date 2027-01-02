//! Post-persistence effect execution for [`super::NodeDriver`].

use crate::member::backend::RaftStorageBackend;
use crate::member::backend::RaftTransportBackend;

type Effect = molten_raft_core::model::ReplicaEffect;

impl<S: RaftStorageBackend, T: RaftTransportBackend> super::NodeDriver<S, T> {
    pub(super) fn execute_post_persist_effect(&mut self, effect: Effect) {
        match effect {
            Effect::Send { envelope } => {
                super::envelope::send_message(self, envelope);
            }
            Effect::ArmElectionTimer { .. } => {
                self.ticks_since_reset = 0;
                self.reseed_election_timeout();
            }
            Effect::ArmHeartbeatTimer => {
                self.heartbeat_ticks_elapsed = 0;
            }
            Effect::RestoreApplicationSnapshot { snapshot } => {
                self.restore_application_snapshot(&snapshot);
            }
            Effect::ApplyCommitted { entries } => {
                if let Err(err) = super::apply::committed_entries(self, &entries) {
                    self.last_error = Some(err.to_string());
                }
            }
            Effect::ProposalOutcome {
                request_ref,
                disposition,
                ..
            } => {
                self.handle_proposal_outcome(&request_ref, disposition);
            }
            Effect::ReadOutcome {
                request_ref,
                mode,
                disposition,
                observed_index,
            } => {
                self.handle_read_outcome(&request_ref, mode, disposition, observed_index);
            }
            Effect::LifecycleChanged { .. }
            | Effect::PersistHardState { .. }
            | Effect::PersistRebuildMarker { .. }
            | Effect::PersistEntries { .. }
            | Effect::FlushLog { .. }
            | Effect::PersistCommit { .. }
            | Effect::PersistSnapshot { .. } => {}
        }
    }

    fn restore_application_snapshot(&mut self, snapshot: &molten_raft_core::model::ReplicaSnapshot) {
        let loaded_bytes = if self.pending_snapshot_bytes.is_none() {
            match self.store.load_snapshot_bytes() {
                Ok(bytes) => bytes,
                Err(err) => {
                    self.halt_on_storage_error(&err);
                    return;
                }
            }
        } else {
            None
        };
        if let Some(bytes) = self.pending_snapshot_bytes.as_deref().or(loaded_bytes.as_deref()) {
            match self.state_machine.install_snapshot(
                molten_raft_core::model::LogPosition {
                    index: snapshot.last_included_index,
                    term: snapshot.last_included_term,
                },
                bytes,
            ) {
                Ok(()) => {
                    self.seeded = true;
                    self.snapshots_installed = self.snapshots_installed.saturating_add(1);
                    self.verified_last_applied = snapshot.last_included_index;
                    self.replica.last_applied = snapshot.last_included_index;
                    debug_assert!(self.seeded);
                    debug_assert_eq!(self.verified_last_applied, snapshot.last_included_index);
                    crate::member::recovery::apply::restore_snapshot_fence(
                        &self.identity,
                        snapshot,
                        self.replica.current_term,
                        &mut self.term_fence,
                        &mut self.highest_fencing_token,
                    );
                    super::dispatch::persist_current_hard_state(self);
                }
                Err(err) => {
                    let _ = self.halt_on_apply_error(format!("install snapshot failed: {err}"));
                }
            }
        }
    }

    fn handle_proposal_outcome(
        &mut self,
        request_ref: &str,
        disposition: molten_raft_core::model::ProposalDisposition,
    ) {
        if !matches!(disposition, molten_raft_core::model::ProposalDisposition::Committed)
            && let Some(pending) = self.pending_proposals.remove(request_ref)
        {
            let err = match disposition {
                molten_raft_core::model::ProposalDisposition::Retryable => crate::member::NodeError::NotLeader {
                    node_id: self.replica.node_id.clone(),
                    term: self.replica.current_term,
                    leader_hint: self.replica.leader_id.clone(),
                },
                other => crate::member::NodeError::Apply(format!("proposal rejected: {other:?}")),
            };
            self.send_reply(pending.reply, Err(err));
        }
    }

    fn handle_read_outcome(
        &mut self,
        request_ref: &str,
        mode: molten_raft_core::model::ReadMode,
        disposition: molten_raft_core::model::ReadDisposition,
        observed_index: u64,
    ) {
        let Some(pending) = self.pending_reads.remove(request_ref) else {
            return;
        };
        debug_assert!(!request_ref.is_empty());
        debug_assert!(!self.pending_reads.contains_key(request_ref));
        type Disp = molten_raft_core::model::ReadDisposition;
        let result = match disposition {
            Disp::Current | Disp::Local
                if mode == molten_raft_core::model::ReadMode::Linearizable
                    && self.verified_last_applied < observed_index =>
            {
                Err(crate::member::NodeError::LeaderNotReady {
                    term: self.replica.current_term,
                })
            }
            Disp::Current | Disp::Local => Ok(crate::member::ReadBarrierOutcome {
                node_id: self.replica.node_id.clone(),
                term: self.replica.current_term,
                mode: mode.as_str().to_owned(),
                observed_index,
            }),
            Disp::Retryable if mode == molten_raft_core::model::ReadMode::Lease => {
                Err(crate::member::NodeError::UnsupportedReadMode {
                    mode,
                    reason: "ReadMode::Lease is denied fail-closed".to_owned(),
                })
            }
            Disp::Retryable if self.replica.role != molten_raft_core::model::ReplicaRole::Leader => {
                Err(crate::member::NodeError::NotLeader {
                    node_id: self.replica.node_id.clone(),
                    term: self.replica.current_term,
                    leader_hint: self.replica.leader_id.clone(),
                })
            }
            Disp::Retryable => Err(crate::member::NodeError::QuorumUnavailable {
                term: self.replica.current_term,
            }),
            Disp::Denied => Err(crate::member::NodeError::Apply("raft read denied".to_owned())),
        };
        self.send_reply(pending.reply, result);
    }
}
