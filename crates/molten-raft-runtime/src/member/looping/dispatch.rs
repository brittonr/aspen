//! Persistence-before-send effect partitioning, atomic batch execution, and post-persist effect
//! dispatch for [`super::RuntimeDriver`].

use crate::member::backend::RaftStorageBackend;
use crate::member::backend::RaftTransportBackend;

pub(super) fn partition_effects(
    effects: Vec<molten_raft_core::model::ReplicaEffect>,
) -> (Vec<molten_raft_core::model::ReplicaEffect>, Vec<molten_raft_core::model::ReplicaEffect>) {
    // Crash-safe durability order:
    // 1. Log entries & flushes (`PersistEntries`, `FlushLog`) so log indexes exist on disk before any
    //    commit_index or hard state referencing them is persisted.
    // 2. Snapshots (`PersistSnapshot`) so compacted prefixes are durable before metadata commits.
    // 3. Hard state & commit markers (`PersistRebuildMarker`, `PersistHardState`, `PersistCommit`).
    let cap = effects.len();
    let mut entries_and_flush = Vec::with_capacity(cap);
    let mut snapshots = Vec::with_capacity(cap);
    let mut hard_state_and_commit = Vec::with_capacity(cap);
    let mut post_persist = Vec::with_capacity(cap);
    for effect in effects {
        match effect {
            molten_raft_core::model::ReplicaEffect::PersistEntries { .. }
            | molten_raft_core::model::ReplicaEffect::FlushLog { .. } => entries_and_flush.push(effect),
            molten_raft_core::model::ReplicaEffect::PersistSnapshot { .. } => snapshots.push(effect),
            molten_raft_core::model::ReplicaEffect::PersistRebuildMarker { .. }
            | molten_raft_core::model::ReplicaEffect::PersistHardState { .. }
            | molten_raft_core::model::ReplicaEffect::PersistCommit { .. } => hard_state_and_commit.push(effect),
            other => post_persist.push(other),
        }
    }
    let mut persistence = Vec::with_capacity(entries_and_flush.len() + snapshots.len() + hard_state_and_commit.len());
    persistence.extend(entries_and_flush);
    persistence.extend(snapshots);
    persistence.extend(hard_state_and_commit);
    (persistence, post_persist)
}

impl<S: RaftStorageBackend, T: RaftTransportBackend> super::RuntimeDriver<S, T> {
    pub(super) fn execute_persistence_batch(
        &mut self,
        next_replica: &molten_raft_core::model::ReplicaState,
        effects: Vec<molten_raft_core::model::ReplicaEffect>,
    ) -> Result<(), crate::member::RuntimeError> {
        if effects.is_empty() {
            return Ok(());
        }
        let total_entries: usize = effects
            .iter()
            .map(|effect| match effect {
                molten_raft_core::model::ReplicaEffect::PersistEntries { entries: batch, .. } => batch.len(),
                _ => 0,
            })
            .sum();
        let mut truncate_from: Option<u64> = None;
        let mut entries: Vec<molten_raft_core::model::ReplicatedEntry> = Vec::with_capacity(total_entries);
        let mut snapshot_effect: Option<(molten_raft_core::model::ReplicaSnapshot, bool)> = None;
        let mut hard_state: Option<crate::storage::PersistedHardState> = None;

        for effect in effects {
            match effect {
                molten_raft_core::model::ReplicaEffect::PersistEntries {
                    truncate_from: tf,
                    entries: batch_entries,
                } => {
                    if let Some(idx) = tf {
                        truncate_from = Some(truncate_from.map_or(idx, |prev| prev.min(idx)));
                    }
                    entries.extend(batch_entries);
                }
                molten_raft_core::model::ReplicaEffect::FlushLog { .. } => {}
                molten_raft_core::model::ReplicaEffect::PersistSnapshot {
                    snapshot,
                    is_suffix_retained,
                } => {
                    snapshot_effect = Some((snapshot, is_suffix_retained));
                    hard_state = Some(self.hard_state_snapshot_for(
                        next_replica,
                        next_replica.current_term,
                        next_replica.voted_for.clone(),
                        matches!(next_replica.rejoin, molten_raft_core::model::ReplicaRejoin::Recovering(_)),
                    ));
                }
                molten_raft_core::model::ReplicaEffect::PersistHardState {
                    term,
                    voted_for,
                    is_recovery_required,
                } => {
                    hard_state =
                        Some(self.hard_state_snapshot_for(next_replica, term, voted_for, is_recovery_required));
                }
                molten_raft_core::model::ReplicaEffect::PersistRebuildMarker { .. }
                | molten_raft_core::model::ReplicaEffect::PersistCommit { .. } => {
                    hard_state = Some(self.hard_state_snapshot_for(
                        next_replica,
                        next_replica.current_term,
                        next_replica.voted_for.clone(),
                        matches!(next_replica.rejoin, molten_raft_core::model::ReplicaRejoin::Recovering(_)),
                    ));
                }
                _ => {}
            }
        }

        if truncate_from.is_none() && entries.is_empty() && snapshot_effect.is_none() && hard_state.is_none() {
            return Ok(());
        }

        let loaded_snapshot_bytes = if snapshot_effect.is_some() && self.pending_snapshot_bytes.is_none() {
            self.store.load_snapshot_bytes()?
        } else {
            None
        };

        let snapshot_write = match &snapshot_effect {
            Some((snapshot, retain_suffix)) => {
                let Some(bytes) = self.pending_snapshot_bytes.as_deref().or(loaded_snapshot_bytes.as_deref()) else {
                    return Err(crate::member::RuntimeError::Storage(format!(
                        "cannot persist snapshot at index {}: snapshot bytes unavailable",
                        snapshot.last_included_index
                    )));
                };
                Some(crate::storage::AtomicSnapshotWrite {
                    snapshot,
                    bytes,
                    retain_suffix: *retain_suffix,
                })
            }
            None => None,
        };

        let batch = crate::storage::RaftStepBatch {
            truncate_from,
            entries: &entries,
            payloads: &self.payloads,
            snapshot: snapshot_write,
            hard_state: hard_state.as_ref(),
        };
        self.store.persist_step_atomic(&batch)?;

        if snapshot_effect.is_some() {
            let referenced: std::collections::BTreeSet<String> = next_replica
                .log
                .iter()
                .filter(|entry| !entry.is_leader_noop())
                .map(|entry| entry.command_ref.clone())
                .collect();
            self.payloads.retain(|command_ref, _| referenced.contains(command_ref));
        }
        Ok(())
    }

    pub(super) fn execute_post_persist_effect(&mut self, effect: molten_raft_core::model::ReplicaEffect) {
        match effect {
            molten_raft_core::model::ReplicaEffect::Send { envelope } => {
                self.send_envelope(envelope);
            }
            molten_raft_core::model::ReplicaEffect::ArmElectionTimer { .. } => {
                self.ticks_since_reset = 0;
                self.reseed_election_timeout();
            }
            molten_raft_core::model::ReplicaEffect::ArmHeartbeatTimer => {
                self.heartbeat_ticks_elapsed = 0;
            }
            molten_raft_core::model::ReplicaEffect::RestoreApplicationSnapshot { snapshot } => {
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
                        snapshot.last_included_index,
                        snapshot.last_included_term,
                        bytes,
                    ) {
                        Ok(()) => {
                            self.seeded = true;
                            self.snapshots_installed = self.snapshots_installed.saturating_add(1);
                            self.verified_last_applied = snapshot.last_included_index;
                            self.replica.last_applied = snapshot.last_included_index;
                            crate::member::recovery::apply::restore_snapshot_fence(
                                &self.identity,
                                &snapshot,
                                self.replica.current_term,
                                &mut self.term_fence,
                                &mut self.highest_fencing_token,
                            );
                            let hard = self.hard_state_snapshot(
                                self.replica.current_term,
                                self.replica.voted_for.clone(),
                                matches!(self.replica.rejoin, molten_raft_core::model::ReplicaRejoin::Recovering(_)),
                            );
                            if let Err(err) = self.store.save_hard_state(&hard) {
                                self.halt_on_storage_error(&err);
                            }
                        }
                        Err(err) => {
                            let _ = self.halt_on_apply_error(format!("install snapshot failed: {err}"));
                        }
                    }
                }
            }
            molten_raft_core::model::ReplicaEffect::ApplyCommitted { entries } => {
                if let Err(err) = self.apply_committed_entries(&entries) {
                    self.last_error = Some(err.to_string());
                }
            }
            molten_raft_core::model::ReplicaEffect::ProposalOutcome {
                request_ref,
                disposition,
                ..
            } => {
                if !matches!(disposition, molten_raft_core::model::ProposalDisposition::Committed)
                    && let Some(pending) = self.pending_proposals.remove(&request_ref)
                {
                    let err = match disposition {
                        molten_raft_core::model::ProposalDisposition::Retryable => {
                            crate::member::RuntimeError::NotLeader {
                                node_id: self.replica.node_id.clone(),
                                term: self.replica.current_term,
                                leader_hint: self.replica.leader_id.clone(),
                            }
                        }
                        other => crate::member::RuntimeError::Apply(format!("proposal rejected: {other:?}")),
                    };
                    self.send_reply(pending.reply, Err(err));
                }
            }
            molten_raft_core::model::ReplicaEffect::ReadOutcome {
                request_ref,
                mode,
                disposition,
                observed_index,
            } => {
                if let Some(pending) = self.pending_reads.remove(&request_ref) {
                    let result = match disposition {
                        molten_raft_core::model::ReadDisposition::Current
                        | molten_raft_core::model::ReadDisposition::Local => {
                            if mode == molten_raft_core::model::ReadMode::Linearizable
                                && self.verified_last_applied < observed_index
                            {
                                Err(crate::member::RuntimeError::LeaderNotReady {
                                    term: self.replica.current_term,
                                })
                            } else {
                                Ok(crate::member::ReadBarrierOutcome {
                                    node_id: self.replica.node_id.clone(),
                                    term: self.replica.current_term,
                                    mode: mode.as_str().to_owned(),
                                    observed_index,
                                })
                            }
                        }
                        molten_raft_core::model::ReadDisposition::Retryable => {
                            if mode == molten_raft_core::model::ReadMode::Lease {
                                Err(crate::member::RuntimeError::UnsupportedReadMode {
                                    mode,
                                    reason: "ReadMode::Lease is denied fail-closed".to_owned(),
                                })
                            } else if self.replica.role != molten_raft_core::model::ReplicaRole::Leader {
                                Err(crate::member::RuntimeError::NotLeader {
                                    node_id: self.replica.node_id.clone(),
                                    term: self.replica.current_term,
                                    leader_hint: self.replica.leader_id.clone(),
                                })
                            } else {
                                Err(crate::member::RuntimeError::QuorumUnavailable {
                                    term: self.replica.current_term,
                                })
                            }
                        }
                        molten_raft_core::model::ReadDisposition::Denied => {
                            Err(crate::member::RuntimeError::Apply("raft read denied".to_owned()))
                        }
                    };
                    self.send_reply(pending.reply, result);
                }
            }
            molten_raft_core::model::ReplicaEffect::LifecycleChanged { .. }
            | molten_raft_core::model::ReplicaEffect::PersistHardState { .. }
            | molten_raft_core::model::ReplicaEffect::PersistRebuildMarker { .. }
            | molten_raft_core::model::ReplicaEffect::PersistEntries { .. }
            | molten_raft_core::model::ReplicaEffect::FlushLog { .. }
            | molten_raft_core::model::ReplicaEffect::PersistCommit { .. }
            | molten_raft_core::model::ReplicaEffect::PersistSnapshot { .. } => {}
        }
    }
}
