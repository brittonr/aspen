//! Redb-backed atomic durable storage for Raft hard state, replicated log entries
//! (with their content-addressed command payloads), and snapshots.

mod batch;
mod model;
pub(crate) mod namespaced;
mod reads;
mod validation;
mod writes;

#[cfg(test)]
mod tests;

mod reexports {
    pub use super::model::AtomicSnapshotWrite;
    pub use super::model::LoadedStoreMetadata;
    pub use super::model::LoadedStoreState;
    pub use super::model::LogStepBatch;
    pub use super::model::PersistedHardState;
    pub use super::model::PersistedRebuildCause;
    pub use super::namespaced::GroupNamespaceStore;
    pub use super::namespaced::GroupRedbStore;
    pub use super::namespaced::GroupStepBatch;
    pub use super::namespaced::LoadedGroupState;
    pub use super::writes::GenesisSeedParts;
    pub use super::writes::LogSuffixRetention;
}

use redb::ReadableDatabase;

pub use self::reexports::*;

/// Default Redb page cache size (4 MiB) instead of Redb's 1 GiB default.
pub const DEFAULT_REDB_CACHE_BYTES: usize = 4 * 1024 * 1024;
const IN_MEMORY_REDB_CACHE_BYTES: usize = 1024 * 1024;
const PROBE_REDB_CACHE_BYTES: usize = 256 * 1024;

const META_TABLE: redb::TableDefinition<&str, &[u8]> = redb::TableDefinition::new("molten_raft_meta_v1");
const LOG_TABLE: redb::TableDefinition<u64, &[u8]> = redb::TableDefinition::new("molten_raft_log_v1");
const PAYLOAD_TABLE: redb::TableDefinition<&str, &[u8]> = redb::TableDefinition::new("molten_raft_payloads_v1");

const KEY_HARD_STATE: &str = "hard_state";
const KEY_SNAPSHOT_META: &str = "snapshot_meta";
const KEY_SNAPSHOT_BYTES: &str = "snapshot_bytes";
const KEY_GENESIS_SEED_META: &str = "genesis_seed_meta";
const KEY_GENESIS_SEED_BYTES: &str = "genesis_seed_bytes";

pub(super) fn lock_redb<'a>(
    db: &'a std::sync::Mutex<redb::Database>,
    label: &str,
) -> Result<std::sync::MutexGuard<'a, redb::Database>, crate::member::NodeError> {
    db.lock().map_err(|_| crate::member::NodeError::Storage(format!("{label} mutex poisoned")))
}

/// Durable Redb store for one Raft voter.
pub struct RedbLogStore {
    db: std::sync::Mutex<redb::Database>,
    atomic_commits: std::sync::atomic::AtomicU64,
}

impl std::fmt::Debug for RedbLogStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("RedbLogStore")
    }
}

impl RedbLogStore {
    /// Open or create the Redb database at `dir/raft.redb` with the default bounded page cache.
    pub fn open(dir: &std::path::Path) -> Result<Self, crate::member::NodeError> {
        const { assert!(usize::BITS <= u64::BITS) };
        Self::open_with_cache_bytes(dir, DEFAULT_REDB_CACHE_BYTES as u64)
    }

    /// Open or create the Redb database at `dir/raft.redb` with an explicit page cache size.
    pub fn open_with_cache_bytes(dir: &std::path::Path, cache_bytes: u64) -> Result<Self, crate::member::NodeError> {
        let cache_bytes = usize::try_from(cache_bytes)
            .map_err(|_| crate::member::NodeError::Config("redb cache_bytes exceeds platform usize".to_owned()))?;
        std::fs::create_dir_all(dir)
            .map_err(|error| crate::member::NodeError::Storage(format!("create state dir: {error}")))?;
        let db_path = dir.join("raft.redb");
        let db = redb::Database::builder()
            .set_cache_size(cache_bytes)
            .create(&db_path)
            .map_err(|error| crate::member::NodeError::Storage(format!("open redb: {error}")))?;
        Self::init_tables(db)
    }

    /// Create an ephemeral in-memory Redb database (useful for tests without a state directory).
    pub fn in_memory() -> Result<Self, crate::member::NodeError> {
        let db = redb::Database::builder()
            .set_cache_size(IN_MEMORY_REDB_CACHE_BYTES)
            .create_with_backend(redb::backends::InMemoryBackend::new())
            .map_err(|error| crate::member::NodeError::Storage(format!("create in-memory redb: {error}")))?;
        Self::init_tables(db)
    }

    /// Return `true` if `dir/raft.redb` exists and already contains persisted Raft hard state.
    pub fn has_persisted_state(dir: &std::path::Path) -> Result<bool, crate::member::NodeError> {
        let db_path = dir.join("raft.redb");
        if !db_path.exists() {
            return Ok(false);
        }
        match redb::Database::builder().set_cache_size(PROBE_REDB_CACHE_BYTES).open_read_only(&db_path) {
            Ok(db) => Self::has_persisted_hard_state_in_db(&db),
            Err(redb::DatabaseError::RepairAborted) => {
                let db = redb::Database::builder()
                    .set_cache_size(PROBE_REDB_CACHE_BYTES)
                    .open(&db_path)
                    .map_err(|error| crate::member::NodeError::Storage(format!("repair redb during probe: {error}")))?;
                Self::has_persisted_hard_state_in_db(&db)
            }
            Err(error) => Err(crate::member::NodeError::Storage(format!("open redb read-only: {error}"))),
        }
    }

    fn has_persisted_hard_state_in_db<D: ReadableDatabase>(db: &D) -> Result<bool, crate::member::NodeError> {
        let read = db
            .begin_read()
            .map_err(|error| crate::member::NodeError::Storage(format!("begin read txn: {error}")))?;
        let meta = match read.open_table(META_TABLE) {
            Ok(table) => table,
            Err(redb::TableError::TableDoesNotExist(_)) => return Ok(false),
            Err(error) => return Err(crate::member::NodeError::Storage(format!("open meta table: {error}"))),
        };
        let has_hard_state = meta
            .get(KEY_HARD_STATE)
            .map_err(|error| crate::member::NodeError::Storage(format!("read hard_state: {error}")))?
            .is_some();
        Ok(has_hard_state)
    }

    /// Compact the underlying Redb database file to reclaim freed pages on disk.
    pub fn compact(&self) -> Result<bool, crate::member::NodeError> {
        self.lock_db()?
            .compact()
            .map_err(|error| crate::member::NodeError::Storage(format!("compact redb: {error}")))
    }

    pub(super) fn lock_db(&self) -> Result<std::sync::MutexGuard<'_, redb::Database>, crate::member::NodeError> {
        lock_redb(&self.db, "redb")
    }

    fn init_tables(db: redb::Database) -> Result<Self, crate::member::NodeError> {
        let write = db
            .begin_write()
            .map_err(|error| crate::member::NodeError::Storage(format!("init write txn: {error}")))?;
        {
            let _ = write
                .open_table(META_TABLE)
                .map_err(|error| crate::member::NodeError::Storage(format!("init meta table: {error}")))?;
            let _ = write
                .open_table(LOG_TABLE)
                .map_err(|error| crate::member::NodeError::Storage(format!("init log table: {error}")))?;
            let _ = write
                .open_table(PAYLOAD_TABLE)
                .map_err(|error| crate::member::NodeError::Storage(format!("init payload table: {error}")))?;
        }
        write
            .commit()
            .map_err(|error| crate::member::NodeError::Storage(format!("commit init txn: {error}")))?;
        let store = Self {
            db: std::sync::Mutex::new(db),
            atomic_commits: std::sync::atomic::AtomicU64::new(0),
        };
        debug_assert_eq!(store.commit_count(), 0);
        debug_assert!(store.db.lock().is_ok());
        Ok(store)
    }

    /// Total number of Redb write transactions committed on this store handle.
    #[must_use]
    pub fn commit_count(&self) -> u64 {
        self.atomic_commits.load(std::sync::atomic::Ordering::Relaxed)
    }
}
