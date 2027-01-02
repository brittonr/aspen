//! Group-scoped Redb namespaces for Multi-Raft (`(group_id, profile_id, generation)`).
//!
//! Each consensus group stores its hard state, log entries, BLAKE3-verified payloads,
//! snapshot + dynamic `SnapshotConfigBoundary`, and `ConfigLogEntry` suffix in disjoint
//! Redb tables prefixed by
//! [`molten_raft_core::multiraft::GroupRoutingKey::redb_table_namespace`], guaranteeing zero
//! cross-group, cross-profile, or cross-generation state bleed within a shared Redb database.
// r[impl molten.consensus.dynamic_membership_and_multiraft]
// r[impl molten.consensus.live_raft_static_voter_counts]

mod codec;
mod read;
mod write;

pub(super) const KEY_SNAPSHOT_CONFIG: &str = "snapshot_config_boundary";

/// Complete recovered state for one Multi-Raft group namespace.
#[derive(Clone, Debug)]
pub struct LoadedGroupState {
    pub routing_key: molten_raft_core::multiraft::GroupRoutingKey,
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
pub struct GroupRedbStore {
    db: std::sync::Arc<std::sync::Mutex<redb::Database>>,
    atomic_commits: std::sync::Arc<std::sync::atomic::AtomicU64>,
}

impl std::fmt::Debug for GroupRedbStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("GroupRedbStore")
    }
}

impl GroupRedbStore {
    /// Open or create the Multi-Raft Redb database at `dir/multiraft.redb`.
    pub fn open(dir: &std::path::Path) -> Result<Self, crate::member::NodeError> {
        std::fs::create_dir_all(dir)
            .map_err(|err| crate::member::NodeError::Storage(format!("create multiraft dir: {err}")))?;
        let db_path = dir.join("multiraft.redb");
        let db = redb::Database::builder()
            .set_cache_size(super::DEFAULT_REDB_CACHE_BYTES)
            .create(&db_path)
            .map_err(|err| crate::member::NodeError::Storage(format!("open multiraft redb: {err}")))?;
        Ok(Self {
            db: std::sync::Arc::new(std::sync::Mutex::new(db)),
            atomic_commits: std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0)),
        })
    }

    /// Create an ephemeral in-memory Multi-Raft Redb database.
    pub fn in_memory() -> Result<Self, crate::member::NodeError> {
        let db = redb::Database::builder()
            .set_cache_size(super::IN_MEMORY_REDB_CACHE_BYTES)
            .create_with_backend(redb::backends::InMemoryBackend::new())
            .map_err(|err| crate::member::NodeError::Storage(format!("create in-memory multiraft redb: {err}")))?;
        Ok(Self {
            db: std::sync::Arc::new(std::sync::Mutex::new(db)),
            atomic_commits: std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0)),
        })
    }

    /// Open and initialize a strictly isolated table namespace for `routing_key`.
    pub fn open_group(
        &self,
        routing_key: molten_raft_core::multiraft::GroupRoutingKey,
    ) -> Result<GroupNamespaceStore, crate::member::NodeError> {
        let prefix = routing_key.redb_table_namespace();
        let meta_table = format!("{prefix}:meta_v1");
        let log_table = format!("{prefix}:log_v1");
        let payload_table = format!("{prefix}:payloads_v1");
        let config_table = format!("{prefix}:configs_v1");
        let db = super::lock_redb(&self.db, "multiraft redb")?;
        let write = db
            .begin_write()
            .map_err(|err| crate::member::NodeError::Storage(format!("init group txn: {err}")))?;
        {
            let _ = write
                .open_table(redb::TableDefinition::<&str, &[u8]>::new(&meta_table))
                .map_err(|err| crate::member::NodeError::Storage(format!("init group meta table: {err}")))?;
            let _ = write
                .open_table(redb::TableDefinition::<u64, &[u8]>::new(&log_table))
                .map_err(|err| crate::member::NodeError::Storage(format!("init group log table: {err}")))?;
            let _ = write
                .open_table(redb::TableDefinition::<&str, &[u8]>::new(&payload_table))
                .map_err(|err| crate::member::NodeError::Storage(format!("init group payload table: {err}")))?;
            let _ = write
                .open_table(redb::TableDefinition::<u64, &[u8]>::new(&config_table))
                .map_err(|err| crate::member::NodeError::Storage(format!("init group config table: {err}")))?;
        }
        write
            .commit()
            .map_err(|err| crate::member::NodeError::Storage(format!("commit group init: {err}")))?;
        debug_assert!(!prefix.is_empty());
        debug_assert!(meta_table.starts_with(&prefix) && log_table.starts_with(&prefix));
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
}

/// Strictly isolated Redb handle bound to one [`molten_raft_core::multiraft::GroupRoutingKey`].
#[derive(Clone)]
pub struct GroupNamespaceStore {
    pub(super) routing_key: molten_raft_core::multiraft::GroupRoutingKey,
    pub(super) db: std::sync::Arc<std::sync::Mutex<redb::Database>>,
    pub(super) atomic_commits: std::sync::Arc<std::sync::atomic::AtomicU64>,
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
    pub const fn routing_key(&self) -> molten_raft_core::multiraft::GroupRoutingKey {
        self.routing_key
    }

    #[must_use]
    pub fn table_namespace(&self) -> String {
        self.routing_key.redb_table_namespace()
    }
}
