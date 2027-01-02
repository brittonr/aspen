//! Individual durable write operations (hard state, genesis seed, entries, snapshots) for
//! [`super::RedbLogStore`].

use redb::ReadableTable;

/// Borrowed genesis seed fields persisted atomically by
/// [`super::RedbLogStore::save_genesis_seed_parts`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GenesisSeedParts<'a> {
    pub position: molten_raft_core::model::LogPosition,
    pub application_state_ref: &'a str,
    pub bytes: &'a [u8],
}

/// Whether log entries beyond a persisted snapshot boundary are retained or truncated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum LogSuffixRetention {
    RetainSuffix,
    TruncateSuffix,
}

impl super::RedbLogStore {
    /// Atomically persist hard state while enforcing monotonic term progression.
    pub fn save_hard_state(&self, hard_state: &super::PersistedHardState) -> Result<(), crate::member::NodeError> {
        let encoded = serde_json::to_vec(hard_state)
            .map_err(|error| crate::member::NodeError::Storage(format!("encode hard_state: {error}")))?;
        let db = self.lock_db()?;
        let write = db
            .begin_write()
            .map_err(|error| crate::member::NodeError::Storage(format!("begin hard_state txn: {error}")))?;
        {
            let mut meta = write
                .open_table(super::META_TABLE)
                .map_err(|error| crate::member::NodeError::Storage(format!("open meta table: {error}")))?;
            super::validation::validate_term_monotonicity(&meta, hard_state)?;
            let _ = meta
                .insert(super::KEY_HARD_STATE, encoded.as_slice())
                .map_err(|error| crate::member::NodeError::Storage(format!("write hard_state: {error}")))?;
        }
        write
            .commit()
            .map_err(|error| crate::member::NodeError::Storage(format!("commit hard_state: {error}")))?;
        self.atomic_commits.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        debug_assert!(!encoded.is_empty());
        debug_assert!(self.commit_count() >= 1);
        Ok(())
    }

    /// Atomically persist a verified genesis seed snapshot alongside updated hard state.
    pub fn save_genesis_seed(
        &self,
        seed: &crate::protocol::GenesisSeedPayload,
        hard_state: &super::PersistedHardState,
    ) -> Result<(), crate::member::NodeError> {
        self.save_genesis_seed_parts(
            GenesisSeedParts {
                position: molten_raft_core::model::LogPosition {
                    index: seed.snapshot_index,
                    term: seed.snapshot_term,
                },
                application_state_ref: &seed.application_state_ref,
                bytes: &seed.bytes,
            },
            hard_state,
        )
    }

    /// Atomically persist a verified genesis seed snapshot from borrowed bytes without cloning.
    pub fn save_genesis_seed_parts(
        &self,
        seed: GenesisSeedParts<'_>,
        hard_state: &super::PersistedHardState,
    ) -> Result<(), crate::member::NodeError> {
        let GenesisSeedParts {
            position,
            application_state_ref,
            bytes,
        } = seed;
        let (snapshot_index, snapshot_term) = (position.index, position.term);
        if crate::naming::content_ref_bytes(bytes) != application_state_ref {
            return Err(crate::member::NodeError::Storage(
                "genesis seed bytes do not match application_state_ref".to_owned(),
            ));
        }
        let meta_encoded = serde_json::to_vec(&super::model::StoredGenesisSeedMeta {
            snapshot_index,
            snapshot_term,
            application_state_ref: application_state_ref.to_owned(),
        })
        .map_err(|error| crate::member::NodeError::Storage(format!("encode genesis_seed_meta: {error}")))?;
        let hard_encoded = serde_json::to_vec(hard_state)
            .map_err(|error| crate::member::NodeError::Storage(format!("encode hard_state: {error}")))?;
        let db = self.lock_db()?;
        let write = db
            .begin_write()
            .map_err(|error| crate::member::NodeError::Storage(format!("begin genesis_seed txn: {error}")))?;
        {
            let mut meta = write
                .open_table(super::META_TABLE)
                .map_err(|error| crate::member::NodeError::Storage(format!("open meta table: {error}")))?;
            let _ = meta
                .insert(super::KEY_GENESIS_SEED_META, meta_encoded.as_slice())
                .map_err(|error| crate::member::NodeError::Storage(format!("write genesis_seed_meta: {error}")))?;
            let _ = meta
                .insert(super::KEY_GENESIS_SEED_BYTES, bytes)
                .map_err(|error| crate::member::NodeError::Storage(format!("write genesis_seed_bytes: {error}")))?;
            let _ = meta
                .insert(super::KEY_HARD_STATE, hard_encoded.as_slice())
                .map_err(|error| crate::member::NodeError::Storage(format!("write hard_state: {error}")))?;
        }
        debug_assert_eq!(crate::naming::content_ref_bytes(bytes), application_state_ref);
        debug_assert!(!meta_encoded.is_empty() && !hard_encoded.is_empty());
        write
            .commit()
            .map_err(|error| crate::member::NodeError::Storage(format!("commit genesis_seed: {error}")))
    }

    /// Atomically truncate (optional) and append log entries along with their command payloads.
    pub fn persist_entries(
        &self,
        truncate_from: Option<u64>,
        entries: &[molten_raft_core::model::ReplicatedEntry],
        payloads: &std::collections::BTreeMap<String, Vec<u8>>,
    ) -> Result<(), crate::member::NodeError> {
        let db = self.lock_db()?;
        let write = db
            .begin_write()
            .map_err(|error| crate::member::NodeError::Storage(format!("begin entries txn: {error}")))?;
        {
            let mut log_table = write
                .open_table(super::LOG_TABLE)
                .map_err(|error| crate::member::NodeError::Storage(format!("open log table: {error}")))?;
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
            let mut payload_table = write
                .open_table(super::PAYLOAD_TABLE)
                .map_err(|error| crate::member::NodeError::Storage(format!("open payload table: {error}")))?;
            let mut entries_written = 0_usize;
            for entry in entries {
                let encoded = serde_json::to_vec(&super::model::StoredEntry::from(entry))
                    .map_err(|error| crate::member::NodeError::Storage(format!("encode entry: {error}")))?;
                let _ = log_table
                    .insert(entry.index, encoded.as_slice())
                    .map_err(|error| crate::member::NodeError::Storage(format!("write entry: {error}")))?;
                if let Some(bytes) = payloads.get(&entry.command_ref) {
                    let _ = payload_table
                        .insert(entry.command_ref.as_str(), bytes.as_slice())
                        .map_err(|error| crate::member::NodeError::Storage(format!("write payload: {error}")))?;
                }
                entries_written = entries_written.saturating_add(1);
            }
            debug_assert_eq!(entries_written, entries.len());
            debug_assert!(self.db.try_lock().is_err());
        }
        write
            .commit()
            .map_err(|error| crate::member::NodeError::Storage(format!("commit entries: {error}")))
    }

    /// Atomically persist a verified snapshot and compact covered log entries and payloads.
    pub fn persist_snapshot(
        &self,
        snapshot: &molten_raft_core::model::ReplicaSnapshot,
        bytes: &[u8],
        suffix_retention: LogSuffixRetention,
        hard_state: &super::PersistedHardState,
    ) -> Result<(), crate::member::NodeError> {
        if crate::naming::content_ref_bytes(bytes) != snapshot.application_state_ref {
            return Err(crate::member::NodeError::Storage(
                "snapshot bytes do not match application_state_ref".to_owned(),
            ));
        }
        let meta_encoded = serde_json::to_vec(&super::model::StoredSnapshot::from(snapshot))
            .map_err(|error| crate::member::NodeError::Storage(format!("encode snapshot: {error}")))?;
        let hard_encoded = serde_json::to_vec(hard_state)
            .map_err(|error| crate::member::NodeError::Storage(format!("encode hard_state: {error}")))?;

        let mut db = self.lock_db()?;
        let write = db
            .begin_write()
            .map_err(|error| crate::member::NodeError::Storage(format!("begin snapshot txn: {error}")))?;
        {
            let mut meta = write
                .open_table(super::META_TABLE)
                .map_err(|error| crate::member::NodeError::Storage(format!("open meta table: {error}")))?;
            let _ = meta
                .insert(super::KEY_SNAPSHOT_META, meta_encoded.as_slice())
                .map_err(|error| crate::member::NodeError::Storage(format!("write snapshot_meta: {error}")))?;
            let _ = meta
                .insert(super::KEY_SNAPSHOT_BYTES, bytes)
                .map_err(|error| crate::member::NodeError::Storage(format!("write snapshot_bytes: {error}")))?;
            let _ = meta
                .insert(super::KEY_HARD_STATE, hard_encoded.as_slice())
                .map_err(|error| crate::member::NodeError::Storage(format!("write hard_state: {error}")))?;

            let mut log_table = write
                .open_table(super::LOG_TABLE)
                .map_err(|error| crate::member::NodeError::Storage(format!("open log table: {error}")))?;
            let mut payload_table = write
                .open_table(super::PAYLOAD_TABLE)
                .map_err(|error| crate::member::NodeError::Storage(format!("open payload table: {error}")))?;
            super::batch::compact_log_and_prune_payloads(
                &mut log_table,
                &mut payload_table,
                snapshot.last_included_index,
                matches!(suffix_retention, LogSuffixRetention::RetainSuffix),
            )?;
        }
        write
            .commit()
            .map_err(|error| crate::member::NodeError::Storage(format!("commit snapshot: {error}")))?;
        self.atomic_commits.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let _ = db
            .compact()
            .map_err(|error| crate::member::NodeError::Storage(format!("compact snapshot: {error}")))?;
        debug_assert_eq!(crate::naming::content_ref_bytes(bytes), snapshot.application_state_ref);
        debug_assert!(self.commit_count() >= 1);
        Ok(())
    }
}
