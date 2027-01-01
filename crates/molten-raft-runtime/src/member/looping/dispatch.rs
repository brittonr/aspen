//! Persistence-before-send effect partitioning and atomic batch execution for
//! [`super::RuntimeDriver`].

use crate::member::backend::RaftStorageBackend;
use crate::member::backend::RaftTransportBackend;

type Effect = molten_raft_core::model::ReplicaEffect;

pub(super) fn partition_effects(effects: Vec<Effect>) -> (Vec<Effect>, Vec<Effect>) {
    // Crash-safe durability order: (1) log entries & flushes, (2) snapshots, (3) hard state & commits.
    let cap = effects.len();
    let mut entries_and_flush = Vec::with_capacity(cap);
    let mut snapshots = Vec::with_capacity(cap);
    let mut hard_state_and_commit = Vec::with_capacity(cap);
    let mut post_persist = Vec::with_capacity(cap);
    for effect in effects {
        match effect {
            Effect::PersistEntries { .. } | Effect::FlushLog { .. } => entries_and_flush.push(effect),
            Effect::PersistSnapshot { .. } => snapshots.push(effect),
            Effect::PersistRebuildMarker { .. } | Effect::PersistHardState { .. } | Effect::PersistCommit { .. } => {
                hard_state_and_commit.push(effect);
            }
            other => post_persist.push(other),
        }
    }
    let mut persistence = Vec::with_capacity(
        entries_and_flush.len().saturating_add(snapshots.len()).saturating_add(hard_state_and_commit.len()),
    );
    persistence.extend(entries_and_flush);
    persistence.extend(snapshots);
    persistence.extend(hard_state_and_commit);
    (persistence, post_persist)
}

struct CollectedPersistenceBatch {
    truncate_from: Option<u64>,
    entries: Vec<molten_raft_core::model::ReplicatedEntry>,
    snapshot_effect: Option<(molten_raft_core::model::ReplicaSnapshot, bool)>,
    hard_state: Option<crate::storage::PersistedHardState>,
}

fn persisted_entry_count(effect: &Effect) -> usize {
    match effect {
        Effect::PersistEntries { entries: batch, .. } => batch.len(),
        Effect::PersistHardState { .. }
        | Effect::PersistRebuildMarker { .. }
        | Effect::FlushLog { .. }
        | Effect::PersistCommit { .. }
        | Effect::PersistSnapshot { .. }
        | Effect::Send { .. }
        | Effect::ArmElectionTimer { .. }
        | Effect::ArmHeartbeatTimer
        | Effect::RestoreApplicationSnapshot { .. }
        | Effect::ApplyCommitted { .. }
        | Effect::ProposalOutcome { .. }
        | Effect::ReadOutcome { .. }
        | Effect::LifecycleChanged { .. } => 0,
    }
}

impl<S: RaftStorageBackend, T: RaftTransportBackend> super::RuntimeDriver<S, T> {
    fn collect_persistence_batch(
        &self,
        next_replica: &molten_raft_core::model::ReplicaState,
        effects: Vec<Effect>,
    ) -> CollectedPersistenceBatch {
        let total_entries: usize = effects.iter().map(persisted_entry_count).sum();
        let mut truncate_from: Option<u64> = None;
        let mut entries = Vec::with_capacity(total_entries);
        let mut snapshot_effect = None;
        let mut hard_state = None;
        let is_recovering = matches!(next_replica.rejoin, molten_raft_core::model::ReplicaRejoin::Recovering(_));

        for effect in effects {
            match effect {
                Effect::PersistEntries {
                    truncate_from: tf,
                    entries: batch_entries,
                } => {
                    if let Some(idx) = tf {
                        truncate_from = Some(truncate_from.map_or(idx, |prev| prev.min(idx)));
                    }
                    entries.extend(batch_entries);
                }
                Effect::PersistSnapshot {
                    snapshot,
                    is_suffix_retained,
                } => {
                    snapshot_effect = Some((snapshot, is_suffix_retained));
                    hard_state = Some(super::envelope::hard_state_snapshot_for(
                        self,
                        next_replica,
                        next_replica.current_term,
                        next_replica.voted_for.clone(),
                        is_recovering,
                    ));
                }
                Effect::PersistHardState {
                    term,
                    voted_for,
                    is_recovery_required,
                } => {
                    hard_state = Some(super::envelope::hard_state_snapshot_for(
                        self,
                        next_replica,
                        term,
                        voted_for,
                        is_recovery_required,
                    ));
                }
                Effect::PersistRebuildMarker { .. } | Effect::PersistCommit { .. } => {
                    hard_state = Some(super::envelope::hard_state_snapshot_for(
                        self,
                        next_replica,
                        next_replica.current_term,
                        next_replica.voted_for.clone(),
                        is_recovering,
                    ));
                }
                Effect::FlushLog { .. }
                | Effect::Send { .. }
                | Effect::ArmElectionTimer { .. }
                | Effect::ArmHeartbeatTimer
                | Effect::RestoreApplicationSnapshot { .. }
                | Effect::ApplyCommitted { .. }
                | Effect::ProposalOutcome { .. }
                | Effect::ReadOutcome { .. }
                | Effect::LifecycleChanged { .. } => {}
            }
        }
        CollectedPersistenceBatch {
            truncate_from,
            entries,
            snapshot_effect,
            hard_state,
        }
    }

    pub(super) fn execute_persistence_batch(
        &mut self,
        next_replica: &molten_raft_core::model::ReplicaState,
        effects: Vec<Effect>,
    ) -> Result<(), crate::member::RuntimeError> {
        if effects.is_empty() {
            return Ok(());
        }
        let collected = self.collect_persistence_batch(next_replica, effects);
        let has_log_writes = collected.truncate_from.is_some() || !collected.entries.is_empty();
        let has_state_writes = collected.snapshot_effect.is_some() || collected.hard_state.is_some();
        if !has_log_writes && !has_state_writes {
            return Ok(());
        }

        let loaded_snapshot_bytes = if collected.snapshot_effect.is_some() && self.pending_snapshot_bytes.is_none() {
            self.store.load_snapshot_bytes()?
        } else {
            None
        };

        let snapshot_write = match &collected.snapshot_effect {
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
            truncate_from: collected.truncate_from,
            entries: &collected.entries,
            payloads: &self.payloads,
            snapshot: snapshot_write,
            hard_state: collected.hard_state.as_ref(),
        };
        self.store.persist_step_atomic(&batch)?;

        if collected.snapshot_effect.is_some() {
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

    pub(super) fn persist_current_hard_state(&mut self) {
        let hard = super::envelope::hard_state_snapshot(
            self,
            self.replica.current_term,
            self.replica.voted_for.clone(),
            matches!(self.replica.rejoin, molten_raft_core::model::ReplicaRejoin::Recovering(_)),
        );
        if let Err(err) = self.store.save_hard_state(&hard) {
            self.halt_on_storage_error(&err);
        }
    }
}
