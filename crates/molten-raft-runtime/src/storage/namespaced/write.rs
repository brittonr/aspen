//! Atomic step persistence for [`super::GroupNamespaceStore`].
// r[impl molten.consensus.dynamic_membership_and_multiraft]
// r[impl molten.consensus.live_raft_static_voter_counts]

use redb::ReadableTable;

struct EncodedStepMeta {
    snapshot_meta: Option<Vec<u8>>,
    snapshot_cfg: Option<Vec<u8>>,
    hard_state: Option<Vec<u8>>,
}

fn encode_step_meta(batch: &super::GroupStepBatch<'_>) -> Result<EncodedStepMeta, crate::member::NodeError> {
    let snapshot_meta = if let Some((snap, bytes, _, _)) = batch.snapshot {
        if crate::naming::content_ref_bytes(bytes) != snap.application_state_ref {
            return Err(crate::member::NodeError::Storage(
                "group snapshot bytes mismatch application_state_ref".to_owned(),
            ));
        }
        Some(
            serde_json::to_vec(&super::super::model::StoredSnapshot::from(snap))
                .map_err(|err| crate::member::NodeError::Storage(format!("encode group snapshot: {err}")))?,
        )
    } else {
        None
    };
    let snapshot_cfg = if let Some((_, _, _, Some(boundary))) = batch.snapshot {
        Some(
            serde_json::to_vec(&super::codec::StoredSnapshotConfigBoundary::from(boundary))
                .map_err(|err| crate::member::NodeError::Storage(format!("encode snapshot config boundary: {err}")))?,
        )
    } else {
        None
    };
    let hard_state = batch
        .hard_state
        .map(|hs| {
            serde_json::to_vec(hs).map_err(|err| crate::member::NodeError::Storage(format!("encode hard_state: {err}")))
        })
        .transpose()?;
    debug_assert_eq!(snapshot_meta.is_some(), batch.snapshot.is_some());
    debug_assert_eq!(hard_state.is_some(), batch.hard_state.is_some());
    Ok(EncodedStepMeta {
        snapshot_meta,
        snapshot_cfg,
        hard_state,
    })
}

impl super::GroupNamespaceStore {
    /// Atomically persist one group's step batch in its own disjoint Redb tables.
    pub fn persist_group_step(&self, batch: &super::GroupStepBatch<'_>) -> Result<u64, crate::member::NodeError> {
        super::super::validation::validate_log_batch(batch.entries, batch.payloads)?;
        let encoded = encode_step_meta(batch)?;
        let db = crate::storage::lock_redb(&self.db, "multiraft redb")?;
        let txn = db
            .begin_write()
            .map_err(|err| crate::member::NodeError::Storage(format!("begin group step txn: {err}")))?;
        self.apply_step_tables(&txn, batch, &encoded)?;
        txn.commit().map_err(|err| crate::member::NodeError::Storage(format!("commit group step: {err}")))?;
        Ok(self.atomic_commits.fetch_add(1, std::sync::atomic::Ordering::Relaxed).saturating_add(1))
    }

    fn apply_step_tables(
        &self,
        txn: &redb::WriteTransaction,
        batch: &super::GroupStepBatch<'_>,
        encoded: &EncodedStepMeta,
    ) -> Result<(), crate::member::NodeError> {
        let mut meta = txn
            .open_table(redb::TableDefinition::<&str, &[u8]>::new(&self.meta_table))
            .map_err(|err| crate::member::NodeError::Storage(format!("open group meta: {err}")))?;
        if let Some(hs) = batch.hard_state {
            super::super::validation::validate_hard_state_monotonicity(&meta, hs)?;
        }
        let mut log = txn
            .open_table(redb::TableDefinition::<u64, &[u8]>::new(&self.log_table))
            .map_err(|err| crate::member::NodeError::Storage(format!("open group log: {err}")))?;
        let mut payloads = txn
            .open_table(redb::TableDefinition::<&str, &[u8]>::new(&self.payload_table))
            .map_err(|err| crate::member::NodeError::Storage(format!("open group payloads: {err}")))?;
        let mut configs = txn
            .open_table(redb::TableDefinition::<u64, &[u8]>::new(&self.config_table))
            .map_err(|err| crate::member::NodeError::Storage(format!("open group configs: {err}")))?;

        if let Some(from) = batch.truncate_from {
            truncate_u64_table(&mut log, from)?;
            truncate_u64_table(&mut configs, from)?;
        }
        for entry in batch.entries {
            let bytes = serde_json::to_vec(&super::super::model::StoredEntry::from(entry))
                .map_err(|err| crate::member::NodeError::Storage(format!("encode group entry: {err}")))?;
            let _ = log
                .insert(entry.index, bytes.as_slice())
                .map_err(|err| crate::member::NodeError::Storage(format!("insert group entry: {err}")))?;
            if let Some(cmd_bytes) = batch.payloads.get(&entry.command_ref) {
                let _ = payloads
                    .insert(entry.command_ref.as_str(), cmd_bytes.as_slice())
                    .map_err(|err| crate::member::NodeError::Storage(format!("insert group payload: {err}")))?;
            }
        }
        for cfg_entry in batch.config_entries {
            let bytes = serde_json::to_vec(&super::codec::StoredConfigLogEntry::from(cfg_entry))
                .map_err(|err| crate::member::NodeError::Storage(format!("encode config entry: {err}")))?;
            let _ = configs
                .insert(cfg_entry.log_index, bytes.as_slice())
                .map_err(|err| crate::member::NodeError::Storage(format!("insert config entry: {err}")))?;
        }
        if let (Some((snap, snap_bytes, retain_suffix, _)), Some(meta_bytes)) = (batch.snapshot, &encoded.snapshot_meta)
        {
            let _ = meta
                .insert(super::super::KEY_SNAPSHOT_META, meta_bytes.as_slice())
                .map_err(|err| crate::member::NodeError::Storage(format!("write snapshot meta: {err}")))?;
            let _ = meta
                .insert(super::super::KEY_SNAPSHOT_BYTES, snap_bytes)
                .map_err(|err| crate::member::NodeError::Storage(format!("write snapshot bytes: {err}")))?;
            if let Some(cfg_bytes) = &encoded.snapshot_cfg {
                let _ = meta
                    .insert(super::KEY_SNAPSHOT_CONFIG, cfg_bytes.as_slice())
                    .map_err(|err| crate::member::NodeError::Storage(format!("write snapshot config: {err}")))?;
            }
            compact_u64_table(&mut log, snap.last_included_index, retain_suffix)?;
            compact_u64_table(&mut configs, snap.last_included_index, retain_suffix)?;
        }
        if let Some(hs_bytes) = &encoded.hard_state {
            let _ = meta
                .insert(super::super::KEY_HARD_STATE, hs_bytes.as_slice())
                .map_err(|err| crate::member::NodeError::Storage(format!("write hard state: {err}")))?;
        }
        debug_assert_eq!(encoded.snapshot_meta.is_some(), batch.snapshot.is_some());
        debug_assert_eq!(encoded.hard_state.is_some(), batch.hard_state.is_some());
        Ok(())
    }
}

fn truncate_u64_table(table: &mut redb::Table<'_, u64, &[u8]>, from: u64) -> Result<(), crate::member::NodeError> {
    let keys: Vec<u64> = table
        .range(from..)
        .map_err(|err| crate::member::NodeError::Storage(format!("range truncate: {err}")))?
        .filter_map(|row| row.ok().map(|(k, _)| k.value()))
        .collect();
    for key in keys {
        let _ = table
            .remove(key)
            .map_err(|err| crate::member::NodeError::Storage(format!("remove truncated key {key}: {err}")))?;
    }
    Ok(())
}

fn compact_u64_table(
    table: &mut redb::Table<'_, u64, &[u8]>,
    last_included: u64,
    retain_suffix: bool,
) -> Result<(), crate::member::NodeError> {
    let keys: Vec<u64> = if retain_suffix {
        table
            .range(..=last_included)
            .map_err(|err| crate::member::NodeError::Storage(format!("range compact: {err}")))?
            .filter_map(|row| row.ok().map(|(k, _)| k.value()))
            .collect()
    } else {
        table
            .iter()
            .map_err(|err| crate::member::NodeError::Storage(format!("iter clear: {err}")))?
            .filter_map(|row| row.ok().map(|(k, _)| k.value()))
            .collect()
    };
    debug_assert!(!retain_suffix || keys.iter().all(|k| *k <= last_included));
    debug_assert!(keys.windows(2).all(|w| w[0] < w[1]));
    for key in keys {
        let _ = table
            .remove(key)
            .map_err(|err| crate::member::NodeError::Storage(format!("compact key {key}: {err}")))?;
    }
    Ok(())
}
