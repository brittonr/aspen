//! Committed entry application and periodic/genesis snapshot creation for [`super::RuntimeDriver`].

use molten_raft_core::identity::ReplicaIdentity as _;
use molten_raft_core::model::ReplicaEvent;
use molten_raft_core::model::ReplicaRejoin;
use molten_raft_core::model::ReplicaRole;
use molten_raft_core::model::ReplicatedEntry;
use molten_raft_core::transition::is_snapshot_due;

use super::RuntimeDriver;
use crate::identity::content_ref_bytes;
use crate::node::CommitOutcome;
use crate::node::RuntimeError;
use crate::node::TermFence;
use crate::node::backend::RaftStorageBackend;
use crate::node::backend::RaftTransportBackend;
use crate::node::compute_fencing_token;

impl<S: RaftStorageBackend, T: RaftTransportBackend> RuntimeDriver<S, T> {
    pub(in crate::node) fn apply_committed_entries(&mut self, entries: &[ReplicatedEntry]) -> Result<(), RuntimeError> {
        for entry in entries {
            if let Some(err) = self.halted_error() {
                return Err(err);
            }
            if entry.is_leader_noop() {
                if let Ok(token) = compute_fencing_token(entry.term, entry.index)
                    && let Ok(entry_ref) = self.identity.entry_ref(entry)
                {
                    if token > self.highest_fencing_token {
                        self.highest_fencing_token = token;
                    }
                    self.term_fence = Some(TermFence {
                        term: entry.term,
                        term_start_index: entry.index,
                        token,
                        commit_receipt_ref: entry_ref,
                    });
                }
                let prev_applied = self.verified_last_applied;
                self.verified_last_applied = entry.index;
                self.replica.last_applied = entry.index;
                let hard = self.hard_state_snapshot(
                    self.replica.current_term,
                    self.replica.voted_for.clone(),
                    matches!(self.replica.rejoin, ReplicaRejoin::Recovering(_)),
                );
                if let Err(err) = self.store.save_hard_state(&hard) {
                    self.verified_last_applied = prev_applied;
                    self.replica.last_applied = prev_applied;
                    self.halt_on_storage_error(&err);
                    return Err(err);
                }
                continue;
            }
            let (fence, commit_receipt_ref) = match self.term_fence.as_ref().filter(|f| f.term == entry.term) {
                Some(active) => (active.token, active.commit_receipt_ref.clone()),
                None => match compute_fencing_token(entry.term, entry.index) {
                    Ok(token) => {
                        if token > self.highest_fencing_token {
                            self.highest_fencing_token = token;
                        }
                        let entry_ref = self.identity.entry_ref(entry).unwrap_or_default();
                        (token, entry_ref)
                    }
                    Err(err) => {
                        let halted_err = self.halt_on_apply_error(err.to_string());
                        if let Some(pending) = self.pending_proposals.remove(&entry.request_ref) {
                            self.send_reply(pending.reply, Err(halted_err.clone()));
                        }
                        return Err(halted_err);
                    }
                },
            };
            let Some(payload) = self.payloads.get(&entry.command_ref).cloned() else {
                let msg =
                    format!("missing command payload for committed entry {} ({})", entry.index, entry.command_ref);
                let err = self.halt_on_apply_error(msg);
                if let Some(pending) = self.pending_proposals.remove(&entry.request_ref) {
                    self.send_reply(pending.reply, Err(err.clone()));
                }
                return Err(err);
            };
            match self.state_machine.apply(entry.index, entry.term, fence, &payload) {
                Ok(response) => {
                    let prev_applied = self.verified_last_applied;
                    let prev_commits = self.applied_commits;
                    self.applied_commits = self.applied_commits.saturating_add(1);
                    self.verified_last_applied = entry.index;
                    self.replica.last_applied = entry.index;
                    let hard = self.hard_state_snapshot(
                        self.replica.current_term,
                        self.replica.voted_for.clone(),
                        matches!(self.replica.rejoin, ReplicaRejoin::Recovering(_)),
                    );
                    if let Err(err) = self.store.save_hard_state(&hard) {
                        self.applied_commits = prev_commits;
                        self.verified_last_applied = prev_applied;
                        self.replica.last_applied = prev_applied;
                        self.halt_on_storage_error(&err);
                        if let Some(pending) = self.pending_proposals.remove(&entry.request_ref) {
                            self.send_reply(pending.reply, Err(err.clone()));
                        }
                        return Err(err);
                    }
                    if let Some(pending) = self.pending_proposals.remove(&entry.request_ref) {
                        let outcome = CommitOutcome {
                            leader_node: self.replica.node_id.clone(),
                            term: entry.term,
                            log_index: entry.index,
                            fencing_token: fence,
                            commit_receipt_ref,
                            command_ref: entry.command_ref.clone(),
                            response,
                        };
                        self.send_reply(pending.reply, Ok(outcome));
                    }
                }
                Err(msg) => {
                    // Fail-closed halt on apply error: do NOT increment `applied_commits`,
                    // do NOT advance `last_applied`, and do NOT persist a skipped index.
                    let err = self.halt_on_apply_error(format!("state machine apply failed at {}: {msg}", entry.index));
                    if let Some(pending) = self.pending_proposals.remove(&entry.request_ref) {
                        self.send_reply(pending.reply, Err(err.clone()));
                    }
                    return Err(err);
                }
            }
        }
        Ok(())
    }

    pub(super) fn maybe_create_snapshot(&mut self) {
        let is_genesis_due = self.needs_genesis_snapshot
            && self.replica.role == ReplicaRole::Leader
            && self.replica.quorum_confirmed_term == Some(self.replica.current_term)
            && self.replica.last_applied >= 1;
        if !is_genesis_due && !is_snapshot_due(&self.replica) {
            return;
        }
        match self.state_machine.create_snapshot() {
            Ok(bytes) => {
                let application_state_ref = content_ref_bytes(&bytes);
                if is_genesis_due {
                    let hard = self.hard_state_snapshot(
                        self.replica.current_term,
                        self.replica.voted_for.clone(),
                        matches!(self.replica.rejoin, ReplicaRejoin::Recovering(_)),
                    );
                    if let Err(err) = self.store.save_genesis_seed_parts(
                        self.replica.last_applied,
                        self.replica.current_term,
                        &application_state_ref,
                        &bytes,
                        &hard,
                    ) {
                        self.halt_on_storage_error(&err);
                        return;
                    }
                    self.has_genesis_seed = true;
                }
                self.pending_snapshot_bytes = Some(bytes);
                self.needs_genesis_snapshot = false;
                self.step(ReplicaEvent::CreateSnapshot { application_state_ref });
                self.pending_snapshot_bytes = None;
            }
            Err(err) => {
                self.last_error = Some(format!("create snapshot failed: {err}"));
            }
        }
    }
}
