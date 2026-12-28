//! Individual durable write operations (hard state, genesis seed, entries, snapshots) for
//! [`super::RedbRaftStore`].

use std::collections::BTreeMap;
use std::sync::atomic::Ordering;

use molten_raft_core::model::ReplicaSnapshot;
use molten_raft_core::model::ReplicatedEntry;
use redb::ReadableTable;

use super::KEY_GENESIS_SEED_BYTES;
use super::KEY_GENESIS_SEED_META;
use super::KEY_HARD_STATE;
use super::KEY_SNAPSHOT_BYTES;
use super::KEY_SNAPSHOT_META;
use super::LOG_TABLE;
use super::META_TABLE;
use super::PAYLOAD_TABLE;
use super::PersistedHardState;
use super::RedbRaftStore;
use super::model::StoredEntry;
use super::model::StoredGenesisSeedMeta;
use super::model::StoredSnapshot;
use super::validation::validate_term_monotonicity;
use crate::identity::content_ref_bytes;
use crate::node::RuntimeError;
use crate::wire::GenesisSeedPayload;

impl RedbRaftStore {
    /// Atomically persist hard state while enforcing monotonic term progression.
    pub fn save_hard_state(&self, hard_state: &PersistedHardState) -> Result<(), RuntimeError> {
        let encoded = serde_json::to_vec(hard_state)
            .map_err(|error| RuntimeError::Storage(format!("encode hard_state: {error}")))?;
        let db = self.lock_db()?;
        let write =
            db.begin_write().map_err(|error| RuntimeError::Storage(format!("begin hard_state txn: {error}")))?;
        {
            let mut meta = write
                .open_table(META_TABLE)
                .map_err(|error| RuntimeError::Storage(format!("open meta table: {error}")))?;
            validate_term_monotonicity(&meta, hard_state)?;
            let _ = meta
                .insert(KEY_HARD_STATE, encoded.as_slice())
                .map_err(|error| RuntimeError::Storage(format!("write hard_state: {error}")))?;
        }
        write.commit().map_err(|error| RuntimeError::Storage(format!("commit hard_state: {error}")))?;
        self.atomic_commits.fetch_add(1, Ordering::Relaxed);
        Ok(())
    }

    /// Atomically persist a verified genesis seed snapshot alongside updated hard state.
    pub fn save_genesis_seed(
        &self,
        seed: &GenesisSeedPayload,
        hard_state: &PersistedHardState,
    ) -> Result<(), RuntimeError> {
        self.save_genesis_seed_parts(
            seed.snapshot_index,
            seed.snapshot_term,
            &seed.application_state_ref,
            &seed.bytes,
            hard_state,
        )
    }

    /// Atomically persist a verified genesis seed snapshot from borrowed bytes without cloning.
    pub fn save_genesis_seed_parts(
        &self,
        snapshot_index: u64,
        snapshot_term: u64,
        application_state_ref: &str,
        bytes: &[u8],
        hard_state: &PersistedHardState,
    ) -> Result<(), RuntimeError> {
        if content_ref_bytes(bytes) != application_state_ref {
            return Err(RuntimeError::Storage("genesis seed bytes do not match application_state_ref".to_owned()));
        }
        let meta_encoded = serde_json::to_vec(&StoredGenesisSeedMeta {
            snapshot_index,
            snapshot_term,
            application_state_ref: application_state_ref.to_owned(),
        })
        .map_err(|error| RuntimeError::Storage(format!("encode genesis_seed_meta: {error}")))?;
        let hard_encoded = serde_json::to_vec(hard_state)
            .map_err(|error| RuntimeError::Storage(format!("encode hard_state: {error}")))?;
        let db = self.lock_db()?;
        let write = db
            .begin_write()
            .map_err(|error| RuntimeError::Storage(format!("begin genesis_seed txn: {error}")))?;
        {
            let mut meta = write
                .open_table(META_TABLE)
                .map_err(|error| RuntimeError::Storage(format!("open meta table: {error}")))?;
            let _ = meta
                .insert(KEY_GENESIS_SEED_META, meta_encoded.as_slice())
                .map_err(|error| RuntimeError::Storage(format!("write genesis_seed_meta: {error}")))?;
            let _ = meta
                .insert(KEY_GENESIS_SEED_BYTES, bytes)
                .map_err(|error| RuntimeError::Storage(format!("write genesis_seed_bytes: {error}")))?;
            let _ = meta
                .insert(KEY_HARD_STATE, hard_encoded.as_slice())
                .map_err(|error| RuntimeError::Storage(format!("write hard_state: {error}")))?;
        }
        write.commit().map_err(|error| RuntimeError::Storage(format!("commit genesis_seed: {error}")))
    }

    /// Atomically truncate (optional) and append log entries along with their command payloads.
    pub fn persist_entries(
        &self,
        truncate_from: Option<u64>,
        entries: &[ReplicatedEntry],
        payloads: &BTreeMap<String, Vec<u8>>,
    ) -> Result<(), RuntimeError> {
        let db = self.lock_db()?;
        let write = db.begin_write().map_err(|error| RuntimeError::Storage(format!("begin entries txn: {error}")))?;
        {
            let mut log_table = write
                .open_table(LOG_TABLE)
                .map_err(|error| RuntimeError::Storage(format!("open log table: {error}")))?;
            if let Some(from) = truncate_from {
                let to_remove: Vec<u64> = log_table
                    .range(from..)
                    .map_err(|error| RuntimeError::Storage(format!("range log table: {error}")))?
                    .filter_map(|row| row.ok().map(|(k, _)| k.value()))
                    .collect();
                for idx in to_remove {
                    let _ = log_table
                        .remove(idx)
                        .map_err(|error| RuntimeError::Storage(format!("truncate log {idx}: {error}")))?;
                }
            }
            let mut payload_table = write
                .open_table(PAYLOAD_TABLE)
                .map_err(|error| RuntimeError::Storage(format!("open payload table: {error}")))?;
            for entry in entries {
                let encoded = serde_json::to_vec(&StoredEntry::from(entry))
                    .map_err(|error| RuntimeError::Storage(format!("encode entry: {error}")))?;
                let _ = log_table
                    .insert(entry.index, encoded.as_slice())
                    .map_err(|error| RuntimeError::Storage(format!("write entry: {error}")))?;
                if let Some(bytes) = payloads.get(&entry.command_ref) {
                    let _ = payload_table
                        .insert(entry.command_ref.as_str(), bytes.as_slice())
                        .map_err(|error| RuntimeError::Storage(format!("write payload: {error}")))?;
                }
            }
        }
        write.commit().map_err(|error| RuntimeError::Storage(format!("commit entries: {error}")))
    }

    /// Atomically persist a verified snapshot and compact covered log entries and payloads.
    pub fn persist_snapshot(
        &self,
        snapshot: &ReplicaSnapshot,
        bytes: &[u8],
        retain_suffix: bool,
        hard_state: &PersistedHardState,
    ) -> Result<(), RuntimeError> {
        if content_ref_bytes(bytes) != snapshot.application_state_ref {
            return Err(RuntimeError::Storage("snapshot bytes do not match application_state_ref".to_owned()));
        }
        let meta_encoded = serde_json::to_vec(&StoredSnapshot::from(snapshot))
            .map_err(|error| RuntimeError::Storage(format!("encode snapshot: {error}")))?;
        let hard_encoded = serde_json::to_vec(hard_state)
            .map_err(|error| RuntimeError::Storage(format!("encode hard_state: {error}")))?;

        let mut db = self.lock_db()?;
        let write = db.begin_write().map_err(|error| RuntimeError::Storage(format!("begin snapshot txn: {error}")))?;
        {
            let mut meta = write
                .open_table(META_TABLE)
                .map_err(|error| RuntimeError::Storage(format!("open meta table: {error}")))?;
            let _ = meta
                .insert(KEY_SNAPSHOT_META, meta_encoded.as_slice())
                .map_err(|error| RuntimeError::Storage(format!("write snapshot_meta: {error}")))?;
            let _ = meta
                .insert(KEY_SNAPSHOT_BYTES, bytes)
                .map_err(|error| RuntimeError::Storage(format!("write snapshot_bytes: {error}")))?;
            let _ = meta
                .insert(KEY_HARD_STATE, hard_encoded.as_slice())
                .map_err(|error| RuntimeError::Storage(format!("write hard_state: {error}")))?;

            let mut log_table = write
                .open_table(LOG_TABLE)
                .map_err(|error| RuntimeError::Storage(format!("open log table: {error}")))?;
            let to_remove: Vec<u64> = if retain_suffix {
                log_table
                    .range(..=snapshot.last_included_index)
                    .map_err(|error| RuntimeError::Storage(format!("range compact log: {error}")))?
                    .filter_map(|row| row.ok().map(|(k, _)| k.value()))
                    .collect()
            } else {
                log_table
                    .iter()
                    .map_err(|error| RuntimeError::Storage(format!("iter clear log: {error}")))?
                    .filter_map(|row| row.ok().map(|(k, _)| k.value()))
                    .collect()
            };
            for idx in to_remove {
                let _ = log_table
                    .remove(idx)
                    .map_err(|error| RuntimeError::Storage(format!("compact log {idx}: {error}")))?;
            }

            // Retain only command payloads still referenced by remaining log entries.
            let mut referenced = std::collections::BTreeSet::new();
            for row in log_table.iter().map_err(|error| RuntimeError::Storage(format!("scan kept entries: {error}")))? {
                if let Ok((_, value)) = row
                    && let Ok(stored) = serde_json::from_slice::<StoredEntry>(value.value())
                {
                    referenced.insert(stored.command_ref);
                }
            }
            let mut payload_table = write
                .open_table(PAYLOAD_TABLE)
                .map_err(|error| RuntimeError::Storage(format!("open payload table: {error}")))?;
            let stale_payloads: Vec<String> = payload_table
                .iter()
                .map_err(|error| RuntimeError::Storage(format!("scan payloads: {error}")))?
                .filter_map(|row| {
                    row.ok().and_then(|(k, _)| {
                        let key = k.value();
                        (!referenced.contains(key)).then(|| key.to_owned())
                    })
                })
                .collect();
            for key in stale_payloads {
                let _ = payload_table
                    .remove(key.as_str())
                    .map_err(|error| RuntimeError::Storage(format!("prune payload: {error}")))?;
            }
        }
        write.commit().map_err(|error| RuntimeError::Storage(format!("commit snapshot: {error}")))?;
        self.atomic_commits.fetch_add(1, Ordering::Relaxed);
        let _ = db.compact().map_err(|error| RuntimeError::Storage(format!("compact snapshot: {error}")))?;
        Ok(())
    }
}
