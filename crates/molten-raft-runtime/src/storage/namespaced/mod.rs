//! Group-scoped Redb namespaces for Multi-Raft (`(group_id, profile_id, generation)`).
//!
//! Each consensus group stores its hard state, log entries, BLAKE3-verified payloads,
//! snapshot + dynamic `SnapshotConfigBoundary`, and `ConfigLogEntry` suffix in disjoint
//! Redb tables prefixed by
//! [`molten_raft_core::multiraft::MultiRaftRoutingKey::redb_table_namespace`], guaranteeing zero
//! cross-group, cross-profile, or cross-generation state bleed within a shared Redb database.
// r[impl molten.consensus.dynamic_membership_and_multiraft]
// r[impl molten.consensus.live_raft_static_voter_counts]

mod codec;
mod read;

use redb::ReadableTable;

pub(super) const KEY_SNAPSHOT_CONFIG: &str = "snapshot_config_boundary";

/// Complete recovered state for one Multi-Raft group namespace.
#[derive(Clone, Debug)]
pub struct LoadedGroupState {
    pub routing_key: molten_raft_core::multiraft::MultiRaftRoutingKey,
    pub hard_state: Option<super::PersistedHardState>,
    pub log: Vec<molten_raft_core::model::ReplicatedEntry>,
    pub payloads: std::collections::BTreeMap<String, Vec<u8>>,
    pub snapshot: Option<(molten_raft_core::model::ReplicaSnapshot, Vec<u8>)>,
    pub snapshot_config: Option<molten_raft_core::reconfig::SnapshotConfigBoundary>,
    pub config_entries: Vec<molten_raft_core::reconfig::ConfigLogEntry>,
}

/// Atomic group-scoped write batch for one Multi-Raft step.
#[derive(Clone, Debug)]
pub struct GroupStepBatch<'a> {
    pub truncate_from: Option<u64>,
    pub entries: &'a [molten_raft_core::model::ReplicatedEntry],
    pub payloads: &'a std::collections::BTreeMap<String, Vec<u8>>,
    pub config_entries: &'a [molten_raft_core::reconfig::ConfigLogEntry],
    pub snapshot: Option<(
        &'a molten_raft_core::model::ReplicaSnapshot,
        &'a [u8],
        bool,
        Option<&'a molten_raft_core::reconfig::SnapshotConfigBoundary>,
    )>,
    pub hard_state: Option<&'a super::PersistedHardState>,
}

/// Shared Redb database hosting multiple isolated Multi-Raft group namespaces.
#[derive(Clone)]
pub struct MultiRaftRedbStore {
    db: std::sync::Arc<std::sync::Mutex<redb::Database>>,
    atomic_commits: std::sync::Arc<std::sync::atomic::AtomicU64>,
}

impl std::fmt::Debug for MultiRaftRedbStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("MultiRaftRedbStore")
    }
}

impl MultiRaftRedbStore {
    /// Open or create the Multi-Raft Redb database at `dir/multiraft.redb`.
    pub fn open(dir: &std::path::Path) -> Result<Self, crate::member::RuntimeError> {
        std::fs::create_dir_all(dir)
            .map_err(|err| crate::member::RuntimeError::Storage(format!("create multiraft dir: {err}")))?;
        let db_path = dir.join("multiraft.redb");
        let db = redb::Database::builder()
            .set_cache_size(super::DEFAULT_REDB_CACHE_BYTES)
            .create(&db_path)
            .map_err(|err| crate::member::RuntimeError::Storage(format!("open multiraft redb: {err}")))?;
        Ok(Self {
            db: std::sync::Arc::new(std::sync::Mutex::new(db)),
            atomic_commits: std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0)),
        })
    }

    /// Create an ephemeral in-memory Multi-Raft Redb database.
    pub fn in_memory() -> Result<Self, crate::member::RuntimeError> {
        let db = redb::Database::builder()
            .set_cache_size(super::IN_MEMORY_REDB_CACHE_BYTES)
            .create_with_backend(redb::backends::InMemoryBackend::new())
            .map_err(|err| crate::member::RuntimeError::Storage(format!("create in-memory multiraft redb: {err}")))?;
        Ok(Self {
            db: std::sync::Arc::new(std::sync::Mutex::new(db)),
            atomic_commits: std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0)),
        })
    }

    /// Open and initialize a strictly isolated table namespace for `routing_key`.
    pub fn open_group(
        &self,
        routing_key: molten_raft_core::multiraft::MultiRaftRoutingKey,
    ) -> Result<GroupNamespaceStore, crate::member::RuntimeError> {
        let prefix = routing_key.redb_table_namespace();
        let meta_table = format!("{prefix}:meta_v1");
        let log_table = format!("{prefix}:log_v1");
        let payload_table = format!("{prefix}:payloads_v1");
        let config_table = format!("{prefix}:configs_v1");
        let db = self.lock_db()?;
        let write = db
            .begin_write()
            .map_err(|err| crate::member::RuntimeError::Storage(format!("init group txn: {err}")))?;
        {
            let _ = write
                .open_table(redb::TableDefinition::<&str, &[u8]>::new(&meta_table))
                .map_err(|err| crate::member::RuntimeError::Storage(format!("init group meta table: {err}")))?;
            let _ = write
                .open_table(redb::TableDefinition::<u64, &[u8]>::new(&log_table))
                .map_err(|err| crate::member::RuntimeError::Storage(format!("init group log table: {err}")))?;
            let _ = write
                .open_table(redb::TableDefinition::<&str, &[u8]>::new(&payload_table))
                .map_err(|err| crate::member::RuntimeError::Storage(format!("init group payload table: {err}")))?;
            let _ = write
                .open_table(redb::TableDefinition::<u64, &[u8]>::new(&config_table))
                .map_err(|err| crate::member::RuntimeError::Storage(format!("init group config table: {err}")))?;
        }
        write
            .commit()
            .map_err(|err| crate::member::RuntimeError::Storage(format!("commit group init: {err}")))?;
        Ok(GroupNamespaceStore {
            routing_key,
            db: std::sync::Arc::clone(&self.db),
            atomic_commits: std::sync::Arc::clone(&self.atomic_commits),
            meta_table,
            log_table,
            payload_table,
            config_table,
        })
    }

    #[must_use]
    pub fn commit_count(&self) -> u64 {
        self.atomic_commits.load(std::sync::atomic::Ordering::Relaxed)
    }

    fn lock_db(&self) -> Result<std::sync::MutexGuard<'_, redb::Database>, crate::member::RuntimeError> {
        self.db
            .lock()
            .map_err(|_| crate::member::RuntimeError::Storage("multiraft redb mutex poisoned".to_owned()))
    }
}

/// Strictly isolated Redb handle bound to one [`molten_raft_core::multiraft::MultiRaftRoutingKey`].
#[derive(Clone)]
pub struct GroupNamespaceStore {
    pub(super) routing_key: molten_raft_core::multiraft::MultiRaftRoutingKey,
    db: std::sync::Arc<std::sync::Mutex<redb::Database>>,
    atomic_commits: std::sync::Arc<std::sync::atomic::AtomicU64>,
    pub(super) meta_table: String,
    pub(super) log_table: String,
    pub(super) payload_table: String,
    pub(super) config_table: String,
}

impl std::fmt::Debug for GroupNamespaceStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GroupNamespaceStore").field("routing_key", &self.routing_key).finish()
    }
}

impl GroupNamespaceStore {
    #[must_use]
    pub const fn routing_key(&self) -> molten_raft_core::multiraft::MultiRaftRoutingKey {
        self.routing_key
    }

    #[must_use]
    pub fn table_namespace(&self) -> String {
        self.routing_key.redb_table_namespace()
    }

    pub(super) fn lock_db(&self) -> Result<std::sync::MutexGuard<'_, redb::Database>, crate::member::RuntimeError> {
        self.db
            .lock()
            .map_err(|_| crate::member::RuntimeError::Storage("multiraft redb mutex poisoned".to_owned()))
    }

    /// Atomically persist one group's step batch in its own disjoint Redb tables.
    pub fn persist_group_step(&self, batch: &GroupStepBatch<'_>) -> Result<u64, crate::member::RuntimeError> {
        super::validation::validate_log_batch(batch.entries, batch.payloads)?;
        let encoded_snapshot_meta = if let Some((snap, bytes, _, _)) = batch.snapshot {
            if crate::naming::content_ref_bytes(bytes) != snap.application_state_ref {
                return Err(crate::member::RuntimeError::Storage(
                    "group snapshot bytes mismatch application_state_ref".to_owned(),
                ));
            }
            Some(
                serde_json::to_vec(&super::model::StoredSnapshot::from(snap))
                    .map_err(|err| crate::member::RuntimeError::Storage(format!("encode group snapshot: {err}")))?,
            )
        } else {
            None
        };
        let encoded_snapshot_cfg = if let Some((_, _, _, Some(boundary))) = batch.snapshot {
            Some(serde_json::to_vec(&codec::StoredSnapshotConfigBoundary::from(boundary)).map_err(|err| {
                crate::member::RuntimeError::Storage(format!("encode snapshot config boundary: {err}"))
            })?)
        } else {
            None
        };
        let encoded_hard_state = batch
            .hard_state
            .map(|hs| {
                serde_json::to_vec(hs)
                    .map_err(|err| crate::member::RuntimeError::Storage(format!("encode hard_state: {err}")))
            })
            .transpose()?;

        let db = self.lock_db()?;
        let write = db
            .begin_write()
            .map_err(|err| crate::member::RuntimeError::Storage(format!("begin group step txn: {err}")))?;
        {
            let mut meta = write
                .open_table(redb::TableDefinition::<&str, &[u8]>::new(&self.meta_table))
                .map_err(|err| crate::member::RuntimeError::Storage(format!("open group meta: {err}")))?;
            if let Some(hs) = batch.hard_state {
                super::validation::validate_hard_state_monotonicity(&meta, hs)?;
            }
            let mut log = write
                .open_table(redb::TableDefinition::<u64, &[u8]>::new(&self.log_table))
                .map_err(|err| crate::member::RuntimeError::Storage(format!("open group log: {err}")))?;
            let mut payloads = write
                .open_table(redb::TableDefinition::<&str, &[u8]>::new(&self.payload_table))
                .map_err(|err| crate::member::RuntimeError::Storage(format!("open group payloads: {err}")))?;
            let mut configs = write
                .open_table(redb::TableDefinition::<u64, &[u8]>::new(&self.config_table))
                .map_err(|err| crate::member::RuntimeError::Storage(format!("open group configs: {err}")))?;

            if let Some(from) = batch.truncate_from {
                truncate_u64_table(&mut log, from)?;
                truncate_u64_table(&mut configs, from)?;
            }
            for entry in batch.entries {
                let bytes = serde_json::to_vec(&super::model::StoredEntry::from(entry))
                    .map_err(|err| crate::member::RuntimeError::Storage(format!("encode group entry: {err}")))?;
                let _ = log
                    .insert(entry.index, bytes.as_slice())
                    .map_err(|err| crate::member::RuntimeError::Storage(format!("insert group entry: {err}")))?;
                if let Some(cmd_bytes) = batch.payloads.get(&entry.command_ref) {
                    let _ = payloads
                        .insert(entry.command_ref.as_str(), cmd_bytes.as_slice())
                        .map_err(|err| crate::member::RuntimeError::Storage(format!("insert group payload: {err}")))?;
                }
            }
            for cfg_entry in batch.config_entries {
                let bytes = serde_json::to_vec(&codec::StoredConfigLogEntry::from(cfg_entry))
                    .map_err(|err| crate::member::RuntimeError::Storage(format!("encode config entry: {err}")))?;
                let _ = configs
                    .insert(cfg_entry.log_index, bytes.as_slice())
                    .map_err(|err| crate::member::RuntimeError::Storage(format!("insert config entry: {err}")))?;
            }
            if let (Some((snap, snap_bytes, retain_suffix, _)), Some(meta_bytes)) =
                (batch.snapshot, &encoded_snapshot_meta)
            {
                let _ = meta
                    .insert(super::KEY_SNAPSHOT_META, meta_bytes.as_slice())
                    .map_err(|err| crate::member::RuntimeError::Storage(format!("write snapshot meta: {err}")))?;
                let _ = meta
                    .insert(super::KEY_SNAPSHOT_BYTES, snap_bytes)
                    .map_err(|err| crate::member::RuntimeError::Storage(format!("write snapshot bytes: {err}")))?;
                if let Some(cfg_bytes) = &encoded_snapshot_cfg {
                    let _ = meta
                        .insert(KEY_SNAPSHOT_CONFIG, cfg_bytes.as_slice())
                        .map_err(|err| crate::member::RuntimeError::Storage(format!("write snapshot config: {err}")))?;
                }
                compact_u64_table(&mut log, snap.last_included_index, retain_suffix)?;
                compact_u64_table(&mut configs, snap.last_included_index, retain_suffix)?;
            }
            if let Some(hs_bytes) = &encoded_hard_state {
                let _ = meta
                    .insert(super::KEY_HARD_STATE, hs_bytes.as_slice())
                    .map_err(|err| crate::member::RuntimeError::Storage(format!("write hard state: {err}")))?;
            }
        }
        write
            .commit()
            .map_err(|err| crate::member::RuntimeError::Storage(format!("commit group step: {err}")))?;
        Ok(self.atomic_commits.fetch_add(1, std::sync::atomic::Ordering::Relaxed).saturating_add(1))
    }
}

fn truncate_u64_table(table: &mut redb::Table<'_, u64, &[u8]>, from: u64) -> Result<(), crate::member::RuntimeError> {
    let keys: Vec<u64> = table
        .range(from..)
        .map_err(|err| crate::member::RuntimeError::Storage(format!("range truncate: {err}")))?
        .filter_map(|row| row.ok().map(|(k, _)| k.value()))
        .collect();
    for key in keys {
        let _ = table
            .remove(key)
            .map_err(|err| crate::member::RuntimeError::Storage(format!("remove truncated key {key}: {err}")))?;
    }
    Ok(())
}

fn compact_u64_table(
    table: &mut redb::Table<'_, u64, &[u8]>,
    last_included: u64,
    retain_suffix: bool,
) -> Result<(), crate::member::RuntimeError> {
    let keys: Vec<u64> = if retain_suffix {
        table
            .range(..=last_included)
            .map_err(|err| crate::member::RuntimeError::Storage(format!("range compact: {err}")))?
            .filter_map(|row| row.ok().map(|(k, _)| k.value()))
            .collect()
    } else {
        table
            .iter()
            .map_err(|err| crate::member::RuntimeError::Storage(format!("iter clear: {err}")))?
            .filter_map(|row| row.ok().map(|(k, _)| k.value()))
            .collect()
    };
    for key in keys {
        let _ = table
            .remove(key)
            .map_err(|err| crate::member::RuntimeError::Storage(format!("compact key {key}: {err}")))?;
    }
    Ok(())
}
