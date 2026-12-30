//! Client proposal and read-index handlers for [`super::RuntimeDriver`].

use crate::member::backend::RaftStorageBackend;
use crate::member::backend::RaftTransportBackend;

impl<S: RaftStorageBackend, T: RaftTransportBackend> super::RuntimeDriver<S, T> {
    fn validate_propose_preconditions(
        &self,
        expected_fence: Option<(u64, u64)>,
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
        if !self.seeded
            || self.needs_genesis_snapshot
            || self.replica.quorum_confirmed_term != Some(self.replica.current_term)
        {
            return Err(crate::member::RuntimeError::LeaderNotReady {
                term: self.replica.current_term,
            });
        }
        let Some(active_fence) = self.term_fence.as_ref().filter(|f| f.term == self.replica.current_term) else {
            return Err(crate::member::RuntimeError::LeaderNotReady {
                term: self.replica.current_term,
            });
        };
        if molten_raft_core::transition::is_cut_off_leader(&self.replica) {
            return Err(crate::member::RuntimeError::QuorumUnavailable {
                term: self.replica.current_term,
            });
        }
        if let Some((exp_term, exp_token)) = expected_fence {
            if exp_token < active_fence.token || exp_term < active_fence.term {
                return Err(crate::member::RuntimeError::StaleFence {
                    presented: exp_token,
                    current: active_fence.token,
                });
            }
            if exp_token > active_fence.token || exp_term > active_fence.term {
                return Err(crate::member::RuntimeError::UnknownFence {
                    presented: exp_token,
                    current: active_fence.token,
                });
            }
        }
        Ok(())
    }

    pub(in crate::member) fn on_propose(
        &mut self,
        expected_fence: Option<(u64, u64)>,
        request_ref: String,
        payload: Vec<u8>,
        reply: tokio::sync::oneshot::Sender<Result<crate::member::CommitOutcome, crate::member::RuntimeError>>,
    ) {
        if let Err(err) = self.validate_propose_preconditions(expected_fence) {
            self.send_reply(reply, Err(err));
            return;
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
