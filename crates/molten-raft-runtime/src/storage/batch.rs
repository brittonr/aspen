//! Single-transaction atomic Raft step group-commit (`W7` crash-safe ordering).

use redb::ReadableTable;

struct EncodedStepWrites<'a> {
    snapshot_meta: Option<Vec<u8>>,
    hard_state: Option<Vec<u8>>,
    entries: Vec<(&'a molten_raft_core::model::ReplicatedEntry, Vec<u8>)>,
}

fn prepare_step_writes<'a>(
    batch: &'a super::LogStepBatch<'a>,
) -> Result<EncodedStepWrites<'a>, crate::member::NodeError> {
    super::validation::validate_log_batch(batch.entries, batch.payloads)?;

    let snapshot_meta = if let Some(ref snap) = batch.snapshot {
        if crate::naming::content_ref_bytes(snap.bytes) != snap.snapshot.application_state_ref {
            return Err(crate::member::NodeError::Storage(
                "snapshot bytes do not match application_state_ref".to_owned(),
            ));
        }
        Some(
            serde_json::to_vec(&super::model::StoredSnapshot::from(snap.snapshot))
                .map_err(|error| crate::member::NodeError::Storage(format!("encode snapshot: {error}")))?,
        )
    } else {
        None
    };

    let hard_state = if let Some(hard_state) = batch.hard_state {
        Some(
            serde_json::to_vec(hard_state)
                .map_err(|error| crate::member::NodeError::Storage(format!("encode hard_state: {error}")))?,
        )
    } else {
        None
    };

    let mut entries = Vec::with_capacity(batch.entries.len());
    for entry in batch.entries {
        let encoded = serde_json::to_vec(&super::model::StoredEntry::from(entry))
            .map_err(|error| crate::member::NodeError::Storage(format!("encode entry: {error}")))?;
        entries.push((entry, encoded));
    }

    debug_assert_eq!(entries.len(), batch.entries.len());
    debug_assert_eq!(hard_state.is_some(), batch.hard_state.is_some());
    Ok(EncodedStepWrites {
        snapshot_meta,
        hard_state,
        entries,
    })
}

fn apply_log_and_payload_writes(
    log_table: &mut redb::Table<'_, u64, &'static [u8]>,
    payload_table: &mut redb::Table<'_, &'static str, &'static [u8]>,
    truncate_from: Option<u64>,
    encoded_entries: &[(&molten_raft_core::model::ReplicatedEntry, Vec<u8>)],
    payloads: &std::collections::BTreeMap<String, Vec<u8>>,
) -> Result<(), crate::member::NodeError> {
    if let Some(from) = truncate_from {
        let to_remove: Vec<u64> = log_table
            .range(from..)
            .map_err(|error| crate::member::NodeError::Storage(format!("range log table: {error}")))?
            .filter_map(|row| row.ok().map(|(k, _)| k.value()))
            .collect();
        for idx in to_remove {
            let _ = log_table
                .remove(idx)
                .map_err(|error| crate::member::NodeError::Storage(format!("truncate log {idx}: {error}")))?;
        }
    }
    for (entry, encoded) in encoded_entries {
        let _ = log_table
            .insert(entry.index, encoded.as_slice())
            .map_err(|error| crate::member::NodeError::Storage(format!("write entry: {error}")))?;
        if let Some(bytes) = payloads.get(&entry.command_ref) {
            let _ = payload_table
                .insert(entry.command_ref.as_str(), bytes.as_slice())
                .map_err(|error| crate::member::NodeError::Storage(format!("write payload: {error}")))?;
        }
    }
    debug_assert!(encoded_entries.iter().all(|(_, buf)| !buf.is_empty()));
    debug_assert!(encoded_entries.iter().all(|(e, _)| !e.command_ref.is_empty()));
    Ok(())
}

pub(super) fn compact_log_and_prune_payloads(
    log_table: &mut redb::Table<'_, u64, &'static [u8]>,
    payload_table: &mut redb::Table<'_, &'static str, &'static [u8]>,
    last_included_index: u64,
    retain_suffix: bool,
) -> Result<(), crate::member::NodeError> {
    let to_remove: Vec<u64> = if retain_suffix {
        log_table
            .range(..=last_included_index)
            .map_err(|error| crate::member::NodeError::Storage(format!("range compact log: {error}")))?
            .filter_map(|row| row.ok().map(|(k, _)| k.value()))
            .collect()
    } else {
        log_table
            .iter()
            .map_err(|error| crate::member::NodeError::Storage(format!("iter clear log: {error}")))?
            .filter_map(|row| row.ok().map(|(k, _)| k.value()))
            .collect()
    };
    for idx in to_remove {
        let _ = log_table
            .remove(idx)
            .map_err(|error| crate::member::NodeError::Storage(format!("compact log {idx}: {error}")))?;
    }

    let mut referenced = std::collections::BTreeSet::new();
    for row in log_table
        .iter()
        .map_err(|error| crate::member::NodeError::Storage(format!("scan kept entries: {error}")))?
    {
        if let Ok((_, value)) = row
            && let Ok(stored) = serde_json::from_slice::<super::model::StoredEntry>(value.value())
        {
            referenced.insert(stored.command_ref);
        }
    }
    let stale_payloads: Vec<String> = payload_table
        .iter()
        .map_err(|error| crate::member::NodeError::Storage(format!("scan payloads: {error}")))?
        .filter_map(|row| {
            row.ok().and_then(|(k, _)| {
                let key = k.value();
                (!referenced.contains(key)).then(|| key.to_owned())
            })
        })
        .collect();
    debug_assert!(retain_suffix || referenced.is_empty());
    debug_assert!(stale_payloads.iter().all(|k| !referenced.contains(k)));
    for key in stale_payloads {
        let _ = payload_table
            .remove(key.as_str())
            .map_err(|error| crate::member::NodeError::Storage(format!("prune payload: {error}")))?;
    }
    Ok(())
}

fn validate_and_write_hard_state(
    meta: &mut redb::Table<'_, &'static str, &'static [u8]>,
    log_table: &redb::Table<'_, u64, &'static [u8]>,
    hard_state: &super::PersistedHardState,
    hard_bytes: &[u8],
) -> Result<(), crate::member::NodeError> {
    if hard_state.rebuild_cause.is_none() && !hard_state.recovery_required {
        let last_log_idx = log_table
            .last()
            .map_err(|error| crate::member::NodeError::Storage(format!("read last log index: {error}")))?
            .map(|(k, _)| k.value())
            .unwrap_or(0);
        let snap_idx = match meta
            .get(super::KEY_SNAPSHOT_META)
            .map_err(|error| crate::member::NodeError::Storage(format!("read snapshot meta bound: {error}")))?
        {
            Some(guard) => {
                let stored: super::model::StoredSnapshot = serde_json::from_slice(guard.value())
                    .map_err(|error| crate::member::NodeError::Storage(format!("decode snapshot_meta: {error}")))?;
                stored.last_included_index
            }
            None => 0,
        };
        let durable_last_index = last_log_idx.max(snap_idx);
        if hard_state.commit_index > durable_last_index {
            return Err(crate::member::NodeError::Storage(format!(
                "W7 invariant violation: commit_index {} exceeds durable log/snapshot index {}",
                hard_state.commit_index, durable_last_index
            )));
        }
        debug_assert!(hard_state.commit_index <= durable_last_index);
    }
    debug_assert!(!hard_bytes.is_empty());
    let _ = meta
        .insert(super::KEY_HARD_STATE, hard_bytes)
        .map_err(|error| crate::member::NodeError::Storage(format!("write hard_state: {error}")))?;
    Ok(())
}

impl super::RedbLogStore {
    /// Group-commit alias for [`Self::persist_step_atomic`].
    pub fn commit_batch(&self, batch: &super::LogStepBatch<'_>) -> Result<u64, crate::member::NodeError> {
        self.persist_step_atomic(batch)
    }

    /// Atomically commit one complete Raft step — optional log truncation/appends with BLAKE3
    /// payload verification, optional snapshot installation/compaction, and updated hard state
    /// (`current_term`, `voted_for`, `commit_index`, `TermFence`) — in **one single Redb write
    /// transaction** (1 fsync total).
    ///
    /// Preserves the W7 crash-safe ordering invariant (log entries and snapshot persisted before
    /// hard-state & commit_index advance within the same atomic commit) and rejects non-monotonic
    /// term regressions, same-term double-votes, fencing-token regressions, and
    /// tampered/non-monotonic log batches fail-closed.
    pub fn persist_step_atomic(&self, batch: &super::LogStepBatch<'_>) -> Result<u64, crate::member::NodeError> {
        let encoded = prepare_step_writes(batch)?;

        let mut db = self.lock_db()?;
        let write = db
            .begin_write()
            .map_err(|error| crate::member::NodeError::Storage(format!("begin atomic step txn: {error}")))?;
        {
            let mut meta = write
                .open_table(super::META_TABLE)
                .map_err(|error| crate::member::NodeError::Storage(format!("open meta table: {error}")))?;

            if let Some(hard_state) = batch.hard_state {
                super::validation::validate_hard_state_monotonicity(&meta, hard_state)?;
            }

            let mut log_table = write
                .open_table(super::LOG_TABLE)
                .map_err(|error| crate::member::NodeError::Storage(format!("open log table: {error}")))?;
            let mut payload_table = write
                .open_table(super::PAYLOAD_TABLE)
                .map_err(|error| crate::member::NodeError::Storage(format!("open payload table: {error}")))?;

            // W7 Step 1: Log truncation + appends + verified command payloads.
            apply_log_and_payload_writes(
                &mut log_table,
                &mut payload_table,
                batch.truncate_from,
                &encoded.entries,
                batch.payloads,
            )?;

            // W7 Step 2: Optional verified snapshot + covered log compaction & payload pruning.
            if let (Some(snap), Some(meta_bytes)) = (&batch.snapshot, &encoded.snapshot_meta) {
                let _ = meta
                    .insert(super::KEY_SNAPSHOT_META, meta_bytes.as_slice())
                    .map_err(|error| crate::member::NodeError::Storage(format!("write snapshot_meta: {error}")))?;
                let _ = meta
                    .insert(super::KEY_SNAPSHOT_BYTES, snap.bytes)
                    .map_err(|error| crate::member::NodeError::Storage(format!("write snapshot_bytes: {error}")))?;
                compact_log_and_prune_payloads(
                    &mut log_table,
                    &mut payload_table,
                    snap.snapshot.last_included_index,
                    snap.retain_suffix,
                )?;
            }

            // W7 Step 3: Validate commit_index against durable log + snapshot boundary, then write hard state.
            if let (Some(hard_state), Some(hard_bytes)) = (batch.hard_state, &encoded.hard_state) {
                validate_and_write_hard_state(&mut meta, &log_table, hard_state, hard_bytes.as_slice())?;
            }
        }
        write
            .commit()
            .map_err(|error| crate::member::NodeError::Storage(format!("commit atomic step: {error}")))?;
        let commits = self.atomic_commits.fetch_add(1, std::sync::atomic::Ordering::Relaxed).saturating_add(1);
        if batch.snapshot.is_some() {
            let _ = db
                .compact()
                .map_err(|error| crate::member::NodeError::Storage(format!("compact snapshot: {error}")))?;
        }
        debug_assert!(commits >= 1);
        debug_assert_eq!(encoded.entries.len(), batch.entries.len());
        Ok(commits)
    }
}
