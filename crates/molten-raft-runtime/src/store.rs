//! Redb-backed atomic durable storage for Raft hard state, replicated log entries
//! (with their content-addressed command payloads), and snapshots.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Mutex;
use std::sync::MutexGuard;
use std::sync::atomic::AtomicU64;
use std::sync::atomic::Ordering;

use molten_raft_core::model::RebuildCause;
use molten_raft_core::model::ReplicaSnapshot;
use molten_raft_core::model::ReplicatedEntry;
use redb::Database;
use redb::ReadableDatabase;
use redb::ReadableTable;
use redb::TableDefinition;
use redb::TableError;
use serde::Deserialize;
use serde::Serialize;

use crate::identity::content_ref_bytes;
use crate::node::RuntimeError;
use crate::wire::GenesisSeedPayload;

/// Default Redb page cache size (4 MiB) instead of Redb's 1 GiB default.
pub const DEFAULT_REDB_CACHE_BYTES: usize = 4 * 1024 * 1024;
const IN_MEMORY_REDB_CACHE_BYTES: usize = 1024 * 1024;
const PROBE_REDB_CACHE_BYTES: usize = 256 * 1024;

const META_TABLE: TableDefinition<&str, &[u8]> = TableDefinition::new("molten_raft_meta_v1");
const LOG_TABLE: TableDefinition<u64, &[u8]> = TableDefinition::new("molten_raft_log_v1");
const PAYLOAD_TABLE: TableDefinition<&str, &[u8]> = TableDefinition::new("molten_raft_payloads_v1");

const KEY_HARD_STATE: &str = "hard_state";
const KEY_SNAPSHOT_META: &str = "snapshot_meta";
const KEY_SNAPSHOT_BYTES: &str = "snapshot_bytes";
const KEY_GENESIS_SEED_META: &str = "genesis_seed_meta";
const KEY_GENESIS_SEED_BYTES: &str = "genesis_seed_bytes";

/// Persisted Raft hard state and local durability boundaries.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PersistedHardState {
    pub current_term: u64,
    pub voted_for: Option<String>,
    pub commit_index: u64,
    pub last_applied: u64,
    pub highest_fencing_token: u64,
    pub recovery_required: bool,
    pub rebuild_cause: Option<PersistedRebuildCause>,
    #[serde(default)]
    pub seeded: bool,
    #[serde(default)]
    pub is_bootstrap_seed: bool,
    #[serde(default)]
    pub applied_commits: u64,
    #[serde(default)]
    pub term_start_index: Option<u64>,
    #[serde(default)]
    pub term_start_entry_ref: Option<String>,
    #[serde(default)]
    pub term_fencing_token: Option<u64>,
}

/// Serializable mirror of `molten_raft_core::model::RebuildCause`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PersistedRebuildCause {
    EmptyStart,
    Detected,
}

impl From<RebuildCause> for PersistedRebuildCause {
    fn from(value: RebuildCause) -> Self {
        match value {
            RebuildCause::EmptyStart => Self::EmptyStart,
            RebuildCause::Detected => Self::Detected,
        }
    }
}

impl From<PersistedRebuildCause> for RebuildCause {
    fn from(value: PersistedRebuildCause) -> Self {
        match value {
            PersistedRebuildCause::EmptyStart => Self::EmptyStart,
            PersistedRebuildCause::Detected => Self::Detected,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct StoredEntry {
    index: u64,
    term: u64,
    request_ref: String,
    command_ref: String,
    command_schema_ref: String,
}

impl From<&ReplicatedEntry> for StoredEntry {
    fn from(entry: &ReplicatedEntry) -> Self {
        Self {
            index: entry.index,
            term: entry.term,
            request_ref: entry.request_ref.clone(),
            command_ref: entry.command_ref.clone(),
            command_schema_ref: entry.command_schema_ref.clone(),
        }
    }
}

impl From<StoredEntry> for ReplicatedEntry {
    fn from(entry: StoredEntry) -> Self {
        Self {
            index: entry.index,
            term: entry.term,
            request_ref: entry.request_ref,
            command_ref: entry.command_ref,
            command_schema_ref: entry.command_schema_ref,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct StoredSnapshot {
    snapshot_ref: String,
    group_binding_ref: String,
    membership_ref: String,
    config_epoch: u64,
    fencing_epoch: u64,
    last_included_index: u64,
    last_included_term: u64,
    application_state_ref: String,
    completed_requests: BTreeMap<String, u64>,
}

impl From<&ReplicaSnapshot> for StoredSnapshot {
    fn from(snap: &ReplicaSnapshot) -> Self {
        Self {
            snapshot_ref: snap.snapshot_ref.clone(),
            group_binding_ref: snap.group_binding_ref.clone(),
            membership_ref: snap.membership_ref.clone(),
            config_epoch: snap.config_epoch,
            fencing_epoch: snap.fencing_epoch,
            last_included_index: snap.last_included_index,
            last_included_term: snap.last_included_term,
            application_state_ref: snap.application_state_ref.clone(),
            completed_requests: snap.completed_requests.clone(),
        }
    }
}

impl From<StoredSnapshot> for ReplicaSnapshot {
    fn from(snap: StoredSnapshot) -> Self {
        Self {
            snapshot_ref: snap.snapshot_ref,
            group_binding_ref: snap.group_binding_ref,
            membership_ref: snap.membership_ref,
            config_epoch: snap.config_epoch,
            fencing_epoch: snap.fencing_epoch,
            last_included_index: snap.last_included_index,
            last_included_term: snap.last_included_term,
            application_state_ref: snap.application_state_ref,
            completed_requests: snap.completed_requests,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct StoredGenesisSeedMeta {
    snapshot_index: u64,
    snapshot_term: u64,
    application_state_ref: String,
}

/// Complete recovered state loaded from a `RedbRaftStore`.
#[derive(Clone, Debug)]
pub struct LoadedStoreState {
    pub hard_state: Option<PersistedHardState>,
    pub log: Vec<ReplicatedEntry>,
    pub payloads: BTreeMap<String, Vec<u8>>,
    pub snapshot: Option<(ReplicaSnapshot, Vec<u8>)>,
    pub genesis_seed: Option<GenesisSeedPayload>,
}

/// Recovered Raft metadata without eagerly materializing large snapshot/genesis blobs in RAM.
#[derive(Clone, Debug)]
pub struct LoadedStoreMetadata {
    pub hard_state: Option<PersistedHardState>,
    pub log: Vec<ReplicatedEntry>,
    pub payloads: BTreeMap<String, Vec<u8>>,
    pub snapshot: Option<ReplicaSnapshot>,
    pub has_genesis_seed: bool,
}

/// Optional verified snapshot write included in an atomic Raft step commit.
#[derive(Clone, Debug)]
pub struct AtomicSnapshotWrite<'a> {
    pub snapshot: &'a ReplicaSnapshot,
    pub bytes: &'a [u8],
    pub retain_suffix: bool,
}

/// Single-transaction group-commit batch for one Raft transition step.
///
/// Commits log truncations/appends (with BLAKE3-verified command payloads),
/// optional verified snapshot compaction, and updated hard-state/commit_index
/// in ONE single atomic Redb write transaction (1 fsync total), preserving the
/// W7 crash-safe ordering invariant and rejecting non-monotonic term regression.
#[derive(Clone, Debug)]
pub struct RaftStepBatch<'a> {
    pub truncate_from: Option<u64>,
    pub entries: &'a [ReplicatedEntry],
    pub payloads: &'a BTreeMap<String, Vec<u8>>,
    pub snapshot: Option<AtomicSnapshotWrite<'a>>,
    pub hard_state: Option<&'a PersistedHardState>,
}

/// Durable Redb store for one Raft voter.
pub struct RedbRaftStore {
    db: Mutex<Database>,
    atomic_commits: AtomicU64,
}

impl std::fmt::Debug for RedbRaftStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("RedbRaftStore")
    }
}

impl RedbRaftStore {
    /// Open or create the Redb database at `dir/raft.redb` with the default bounded page cache.
    pub fn open(dir: &Path) -> Result<Self, RuntimeError> {
        Self::open_with_cache_bytes(dir, DEFAULT_REDB_CACHE_BYTES)
    }

    /// Open or create the Redb database at `dir/raft.redb` with an explicit page cache size.
    pub fn open_with_cache_bytes(dir: &Path, cache_bytes: usize) -> Result<Self, RuntimeError> {
        std::fs::create_dir_all(dir).map_err(|error| RuntimeError::Storage(format!("create state dir: {error}")))?;
        let db_path = dir.join("raft.redb");
        let db = Database::builder()
            .set_cache_size(cache_bytes)
            .create(&db_path)
            .map_err(|error| RuntimeError::Storage(format!("open redb: {error}")))?;
        Self::init_tables(db)
    }

    /// Create an ephemeral in-memory Redb database (useful for tests without a state directory).
    pub fn in_memory() -> Result<Self, RuntimeError> {
        let db = Database::builder()
            .set_cache_size(IN_MEMORY_REDB_CACHE_BYTES)
            .create_with_backend(redb::backends::InMemoryBackend::new())
            .map_err(|error| RuntimeError::Storage(format!("create in-memory redb: {error}")))?;
        Self::init_tables(db)
    }

    /// Return `true` if `dir/raft.redb` exists and already contains persisted Raft hard state.
    pub fn has_persisted_state(dir: &Path) -> Result<bool, RuntimeError> {
        let db_path = dir.join("raft.redb");
        if !db_path.exists() {
            return Ok(false);
        }
        match Database::builder().set_cache_size(PROBE_REDB_CACHE_BYTES).open_read_only(&db_path) {
            Ok(db) => Self::has_persisted_hard_state_in_db(&db),
            Err(redb::DatabaseError::RepairAborted) => {
                let db = Database::builder()
                    .set_cache_size(PROBE_REDB_CACHE_BYTES)
                    .open(&db_path)
                    .map_err(|error| RuntimeError::Storage(format!("repair redb during probe: {error}")))?;
                Self::has_persisted_hard_state_in_db(&db)
            }
            Err(error) => Err(RuntimeError::Storage(format!("open redb read-only: {error}"))),
        }
    }

    fn has_persisted_hard_state_in_db<D: ReadableDatabase>(db: &D) -> Result<bool, RuntimeError> {
        let read = db.begin_read().map_err(|error| RuntimeError::Storage(format!("begin read txn: {error}")))?;
        let meta = match read.open_table(META_TABLE) {
            Ok(table) => table,
            Err(TableError::TableDoesNotExist(_)) => return Ok(false),
            Err(error) => return Err(RuntimeError::Storage(format!("open meta table: {error}"))),
        };
        let has_hard_state = meta
            .get(KEY_HARD_STATE)
            .map_err(|error| RuntimeError::Storage(format!("read hard_state: {error}")))?
            .is_some();
        Ok(has_hard_state)
    }

    /// Compact the underlying Redb database file to reclaim freed pages on disk.
    pub fn compact(&self) -> Result<bool, RuntimeError> {
        self.lock_db()?.compact().map_err(|error| RuntimeError::Storage(format!("compact redb: {error}")))
    }

    fn lock_db(&self) -> Result<MutexGuard<'_, Database>, RuntimeError> {
        self.db.lock().map_err(|_| RuntimeError::Storage("redb mutex poisoned".to_owned()))
    }

    fn init_tables(db: Database) -> Result<Self, RuntimeError> {
        let write = db.begin_write().map_err(|error| RuntimeError::Storage(format!("init write txn: {error}")))?;
        {
            let _ = write
                .open_table(META_TABLE)
                .map_err(|error| RuntimeError::Storage(format!("init meta table: {error}")))?;
            let _ = write
                .open_table(LOG_TABLE)
                .map_err(|error| RuntimeError::Storage(format!("init log table: {error}")))?;
            let _ = write
                .open_table(PAYLOAD_TABLE)
                .map_err(|error| RuntimeError::Storage(format!("init payload table: {error}")))?;
        }
        write.commit().map_err(|error| RuntimeError::Storage(format!("commit init txn: {error}")))?;
        Ok(Self {
            db: Mutex::new(db),
            atomic_commits: AtomicU64::new(0),
        })
    }

    /// Total number of Redb write transactions committed on this store handle.
    #[must_use]
    pub fn commit_count(&self) -> u64 {
        self.atomic_commits.load(Ordering::Relaxed)
    }

    /// Load all persisted hard state, log entries, command payloads, and snapshot.
    pub fn load(&self) -> Result<LoadedStoreState, RuntimeError> {
        let db = self.lock_db()?;
        let read = db.begin_read().map_err(|error| RuntimeError::Storage(format!("begin read txn: {error}")))?;
        let meta = read
            .open_table(META_TABLE)
            .map_err(|error| RuntimeError::Storage(format!("open meta table: {error}")))?;
        let hard_state = match meta
            .get(KEY_HARD_STATE)
            .map_err(|error| RuntimeError::Storage(format!("read hard_state: {error}")))?
        {
            Some(guard) => Some(
                serde_json::from_slice::<PersistedHardState>(guard.value())
                    .map_err(|error| RuntimeError::Storage(format!("decode hard_state: {error}")))?,
            ),
            None => None,
        };
        let snapshot = match (
            meta.get(KEY_SNAPSHOT_META)
                .map_err(|error| RuntimeError::Storage(format!("read snapshot_meta: {error}")))?,
            meta.get(KEY_SNAPSHOT_BYTES)
                .map_err(|error| RuntimeError::Storage(format!("read snapshot_bytes: {error}")))?,
        ) {
            (Some(meta_guard), Some(bytes_guard)) => {
                let stored: StoredSnapshot = serde_json::from_slice(meta_guard.value())
                    .map_err(|error| RuntimeError::Storage(format!("decode snapshot_meta: {error}")))?;
                let bytes = bytes_guard.value().to_vec();
                if content_ref_bytes(&bytes) != stored.application_state_ref {
                    return Err(RuntimeError::Storage(
                        "persisted snapshot bytes do not match application_state_ref".to_owned(),
                    ));
                }
                Some((ReplicaSnapshot::from(stored), bytes))
            }
            (None, None) => None,
            _ => {
                return Err(RuntimeError::Storage("inconsistent snapshot metadata/bytes in Redb".to_owned()));
            }
        };
        let genesis_seed = match (
            meta.get(KEY_GENESIS_SEED_META)
                .map_err(|error| RuntimeError::Storage(format!("read genesis_seed_meta: {error}")))?,
            meta.get(KEY_GENESIS_SEED_BYTES)
                .map_err(|error| RuntimeError::Storage(format!("read genesis_seed_bytes: {error}")))?,
        ) {
            (Some(meta_guard), Some(bytes_guard)) => {
                let stored: StoredGenesisSeedMeta = serde_json::from_slice(meta_guard.value())
                    .map_err(|error| RuntimeError::Storage(format!("decode genesis_seed_meta: {error}")))?;
                let bytes = bytes_guard.value().to_vec();
                if content_ref_bytes(&bytes) != stored.application_state_ref {
                    return Err(RuntimeError::Storage(
                        "persisted genesis seed bytes do not match application_state_ref".to_owned(),
                    ));
                }
                Some(GenesisSeedPayload {
                    snapshot_index: stored.snapshot_index,
                    snapshot_term: stored.snapshot_term,
                    application_state_ref: stored.application_state_ref,
                    bytes,
                })
            }
            (None, None) => None,
            _ => {
                return Err(RuntimeError::Storage("inconsistent genesis seed metadata/bytes in Redb".to_owned()));
            }
        };

        let log_table = read
            .open_table(LOG_TABLE)
            .map_err(|error| RuntimeError::Storage(format!("open log table: {error}")))?;
        let mut log = Vec::new();
        for row in log_table.iter().map_err(|error| RuntimeError::Storage(format!("iter log table: {error}")))? {
            let (_index, value) = row.map_err(|error| RuntimeError::Storage(format!("read log row: {error}")))?;
            let stored: StoredEntry = serde_json::from_slice(value.value())
                .map_err(|error| RuntimeError::Storage(format!("decode log entry: {error}")))?;
            log.push(ReplicatedEntry::from(stored));
        }

        let payload_table = read
            .open_table(PAYLOAD_TABLE)
            .map_err(|error| RuntimeError::Storage(format!("open payload table: {error}")))?;
        let mut payloads = BTreeMap::new();
        for row in payload_table
            .iter()
            .map_err(|error| RuntimeError::Storage(format!("iter payload table: {error}")))?
        {
            let (key, value) = row.map_err(|error| RuntimeError::Storage(format!("read payload row: {error}")))?;
            let command_ref = key.value().to_owned();
            let bytes = value.value().to_vec();
            if content_ref_bytes(&bytes) != command_ref {
                return Err(RuntimeError::Storage(format!("corrupted command payload for {command_ref}")));
            }
            payloads.insert(command_ref, bytes);
        }

        Ok(LoadedStoreState {
            hard_state,
            log,
            payloads,
            snapshot,
            genesis_seed,
        })
    }

    /// Load hard state, log entries, command payloads, and snapshot/seed metadata
    /// without eagerly copying large snapshot/genesis blobs into memory.
    pub fn load_metadata(&self) -> Result<LoadedStoreMetadata, RuntimeError> {
        let db = self.lock_db()?;
        let read = db.begin_read().map_err(|error| RuntimeError::Storage(format!("begin read txn: {error}")))?;
        let meta = read
            .open_table(META_TABLE)
            .map_err(|error| RuntimeError::Storage(format!("open meta table: {error}")))?;
        let hard_state = match meta
            .get(KEY_HARD_STATE)
            .map_err(|error| RuntimeError::Storage(format!("read hard_state: {error}")))?
        {
            Some(guard) => Some(
                serde_json::from_slice::<PersistedHardState>(guard.value())
                    .map_err(|error| RuntimeError::Storage(format!("decode hard_state: {error}")))?,
            ),
            None => None,
        };
        let snapshot = match (
            meta.get(KEY_SNAPSHOT_META)
                .map_err(|error| RuntimeError::Storage(format!("read snapshot_meta: {error}")))?,
            meta.get(KEY_SNAPSHOT_BYTES)
                .map_err(|error| RuntimeError::Storage(format!("read snapshot_bytes: {error}")))?
                .is_some(),
        ) {
            (Some(meta_guard), true) => {
                let stored: StoredSnapshot = serde_json::from_slice(meta_guard.value())
                    .map_err(|error| RuntimeError::Storage(format!("decode snapshot_meta: {error}")))?;
                Some(ReplicaSnapshot::from(stored))
            }
            (None, false) => None,
            _ => {
                return Err(RuntimeError::Storage("inconsistent snapshot metadata/bytes in Redb".to_owned()));
            }
        };
        let has_genesis_seed = match (
            meta.get(KEY_GENESIS_SEED_META)
                .map_err(|error| RuntimeError::Storage(format!("read genesis_seed_meta: {error}")))?
                .is_some(),
            meta.get(KEY_GENESIS_SEED_BYTES)
                .map_err(|error| RuntimeError::Storage(format!("read genesis_seed_bytes: {error}")))?
                .is_some(),
        ) {
            (true, true) => true,
            (false, false) => false,
            _ => {
                return Err(RuntimeError::Storage("inconsistent genesis seed metadata/bytes in Redb".to_owned()));
            }
        };

        let log_table = read
            .open_table(LOG_TABLE)
            .map_err(|error| RuntimeError::Storage(format!("open log table: {error}")))?;
        let mut log = Vec::new();
        for row in log_table.iter().map_err(|error| RuntimeError::Storage(format!("iter log table: {error}")))? {
            let (_index, value) = row.map_err(|error| RuntimeError::Storage(format!("read log row: {error}")))?;
            let stored: StoredEntry = serde_json::from_slice(value.value())
                .map_err(|error| RuntimeError::Storage(format!("decode log entry: {error}")))?;
            log.push(ReplicatedEntry::from(stored));
        }

        let payload_table = read
            .open_table(PAYLOAD_TABLE)
            .map_err(|error| RuntimeError::Storage(format!("open payload table: {error}")))?;
        let mut payloads = BTreeMap::new();
        for row in payload_table
            .iter()
            .map_err(|error| RuntimeError::Storage(format!("iter payload table: {error}")))?
        {
            let (key, value) = row.map_err(|error| RuntimeError::Storage(format!("read payload row: {error}")))?;
            let command_ref = key.value().to_owned();
            let bytes = value.value().to_vec();
            if content_ref_bytes(&bytes) != command_ref {
                return Err(RuntimeError::Storage(format!("corrupted command payload for {command_ref}")));
            }
            payloads.insert(command_ref, bytes);
        }

        Ok(LoadedStoreMetadata {
            hard_state,
            log,
            payloads,
            snapshot,
            has_genesis_seed,
        })
    }

    /// Load and BLAKE3-verify the persisted snapshot bytes on demand.
    pub fn load_snapshot_bytes(&self) -> Result<Option<Vec<u8>>, RuntimeError> {
        let db = self.lock_db()?;
        let read = db.begin_read().map_err(|error| RuntimeError::Storage(format!("begin read txn: {error}")))?;
        let meta = read
            .open_table(META_TABLE)
            .map_err(|error| RuntimeError::Storage(format!("open meta table: {error}")))?;
        match (
            meta.get(KEY_SNAPSHOT_META)
                .map_err(|error| RuntimeError::Storage(format!("read snapshot_meta: {error}")))?,
            meta.get(KEY_SNAPSHOT_BYTES)
                .map_err(|error| RuntimeError::Storage(format!("read snapshot_bytes: {error}")))?,
        ) {
            (Some(meta_guard), Some(bytes_guard)) => {
                let stored: StoredSnapshot = serde_json::from_slice(meta_guard.value())
                    .map_err(|error| RuntimeError::Storage(format!("decode snapshot_meta: {error}")))?;
                let bytes = bytes_guard.value().to_vec();
                if content_ref_bytes(&bytes) != stored.application_state_ref {
                    return Err(RuntimeError::Storage(
                        "persisted snapshot bytes do not match application_state_ref".to_owned(),
                    ));
                }
                Ok(Some(bytes))
            }
            (None, None) => Ok(None),
            _ => Err(RuntimeError::Storage("inconsistent snapshot metadata/bytes in Redb".to_owned())),
        }
    }

    /// Load and BLAKE3-verify the persisted genesis seed snapshot on demand.
    pub fn load_genesis_seed(&self) -> Result<Option<GenesisSeedPayload>, RuntimeError> {
        let db = self.lock_db()?;
        let read = db.begin_read().map_err(|error| RuntimeError::Storage(format!("begin read txn: {error}")))?;
        let meta = read
            .open_table(META_TABLE)
            .map_err(|error| RuntimeError::Storage(format!("open meta table: {error}")))?;
        match (
            meta.get(KEY_GENESIS_SEED_META)
                .map_err(|error| RuntimeError::Storage(format!("read genesis_seed_meta: {error}")))?,
            meta.get(KEY_GENESIS_SEED_BYTES)
                .map_err(|error| RuntimeError::Storage(format!("read genesis_seed_bytes: {error}")))?,
        ) {
            (Some(meta_guard), Some(bytes_guard)) => {
                let stored: StoredGenesisSeedMeta = serde_json::from_slice(meta_guard.value())
                    .map_err(|error| RuntimeError::Storage(format!("decode genesis_seed_meta: {error}")))?;
                let bytes = bytes_guard.value().to_vec();
                if content_ref_bytes(&bytes) != stored.application_state_ref {
                    return Err(RuntimeError::Storage(
                        "persisted genesis seed bytes do not match application_state_ref".to_owned(),
                    ));
                }
                Ok(Some(GenesisSeedPayload {
                    snapshot_index: stored.snapshot_index,
                    snapshot_term: stored.snapshot_term,
                    application_state_ref: stored.application_state_ref,
                    bytes,
                }))
            }
            (None, None) => Ok(None),
            _ => Err(RuntimeError::Storage("inconsistent genesis seed metadata/bytes in Redb".to_owned())),
        }
    }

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

    /// Group-commit alias for [`Self::persist_step_atomic`].
    pub fn commit_batch(&self, batch: &RaftStepBatch<'_>) -> Result<u64, RuntimeError> {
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
    pub fn persist_step_atomic(&self, batch: &RaftStepBatch<'_>) -> Result<u64, RuntimeError> {
        validate_log_batch(batch.entries, batch.payloads)?;

        let encoded_snapshot_meta = if let Some(ref snap) = batch.snapshot {
            if content_ref_bytes(snap.bytes) != snap.snapshot.application_state_ref {
                return Err(RuntimeError::Storage("snapshot bytes do not match application_state_ref".to_owned()));
            }
            Some(
                serde_json::to_vec(&StoredSnapshot::from(snap.snapshot))
                    .map_err(|error| RuntimeError::Storage(format!("encode snapshot: {error}")))?,
            )
        } else {
            None
        };

        let encoded_hard_state = if let Some(hard_state) = batch.hard_state {
            Some(
                serde_json::to_vec(hard_state)
                    .map_err(|error| RuntimeError::Storage(format!("encode hard_state: {error}")))?,
            )
        } else {
            None
        };

        let mut encoded_entries = Vec::with_capacity(batch.entries.len());
        for entry in batch.entries {
            let encoded = serde_json::to_vec(&StoredEntry::from(entry))
                .map_err(|error| RuntimeError::Storage(format!("encode entry: {error}")))?;
            encoded_entries.push((entry, encoded));
        }

        let mut db = self.lock_db()?;
        let write =
            db.begin_write().map_err(|error| RuntimeError::Storage(format!("begin atomic step txn: {error}")))?;
        {
            let mut meta = write
                .open_table(META_TABLE)
                .map_err(|error| RuntimeError::Storage(format!("open meta table: {error}")))?;

            if let Some(hard_state) = batch.hard_state {
                validate_hard_state_monotonicity(&meta, hard_state)?;
            }

            let mut log_table = write
                .open_table(LOG_TABLE)
                .map_err(|error| RuntimeError::Storage(format!("open log table: {error}")))?;
            let mut payload_table = write
                .open_table(PAYLOAD_TABLE)
                .map_err(|error| RuntimeError::Storage(format!("open payload table: {error}")))?;

            // W7 Step 1: Log truncation + appends + verified command payloads.
            if let Some(from) = batch.truncate_from {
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
            for (entry, encoded) in &encoded_entries {
                let _ = log_table
                    .insert(entry.index, encoded.as_slice())
                    .map_err(|error| RuntimeError::Storage(format!("write entry: {error}")))?;
                if let Some(bytes) = batch.payloads.get(&entry.command_ref) {
                    let _ = payload_table
                        .insert(entry.command_ref.as_str(), bytes.as_slice())
                        .map_err(|error| RuntimeError::Storage(format!("write payload: {error}")))?;
                }
            }

            // W7 Step 2: Optional verified snapshot + covered log compaction & payload pruning.
            if let (Some(snap), Some(meta_bytes)) = (&batch.snapshot, &encoded_snapshot_meta) {
                let _ = meta
                    .insert(KEY_SNAPSHOT_META, meta_bytes.as_slice())
                    .map_err(|error| RuntimeError::Storage(format!("write snapshot_meta: {error}")))?;
                let _ = meta
                    .insert(KEY_SNAPSHOT_BYTES, snap.bytes)
                    .map_err(|error| RuntimeError::Storage(format!("write snapshot_bytes: {error}")))?;

                let to_remove: Vec<u64> = if snap.retain_suffix {
                    log_table
                        .range(..=snap.snapshot.last_included_index)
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

                let mut referenced = std::collections::BTreeSet::new();
                for row in
                    log_table.iter().map_err(|error| RuntimeError::Storage(format!("scan kept entries: {error}")))?
                {
                    if let Ok((_, value)) = row
                        && let Ok(stored) = serde_json::from_slice::<StoredEntry>(value.value())
                    {
                        referenced.insert(stored.command_ref);
                    }
                }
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

            // W7 Step 3: Validate commit_index against durable log + snapshot boundary, then write hard state.
            if let (Some(hard_state), Some(hard_bytes)) = (batch.hard_state, &encoded_hard_state) {
                if hard_state.rebuild_cause.is_none() && !hard_state.recovery_required {
                    let last_log_idx = log_table
                        .last()
                        .map_err(|error| RuntimeError::Storage(format!("read last log index: {error}")))?
                        .map(|(k, _)| k.value())
                        .unwrap_or(0);
                    let snap_idx = match meta
                        .get(KEY_SNAPSHOT_META)
                        .map_err(|error| RuntimeError::Storage(format!("read snapshot meta bound: {error}")))?
                    {
                        Some(guard) => {
                            let stored: StoredSnapshot = serde_json::from_slice(guard.value())
                                .map_err(|error| RuntimeError::Storage(format!("decode snapshot_meta: {error}")))?;
                            stored.last_included_index
                        }
                        None => 0,
                    };
                    let durable_last_index = last_log_idx.max(snap_idx);
                    if hard_state.commit_index > durable_last_index {
                        return Err(RuntimeError::Storage(format!(
                            "W7 invariant violation: commit_index {} exceeds durable log/snapshot index {}",
                            hard_state.commit_index, durable_last_index
                        )));
                    }
                }
                let _ = meta
                    .insert(KEY_HARD_STATE, hard_bytes.as_slice())
                    .map_err(|error| RuntimeError::Storage(format!("write hard_state: {error}")))?;
            }
        }
        write.commit().map_err(|error| RuntimeError::Storage(format!("commit atomic step: {error}")))?;
        let commits = self.atomic_commits.fetch_add(1, Ordering::Relaxed).saturating_add(1);
        if batch.snapshot.is_some() {
            let _ = db.compact().map_err(|error| RuntimeError::Storage(format!("compact snapshot: {error}")))?;
        }
        Ok(commits)
    }
}

fn validate_log_batch(entries: &[ReplicatedEntry], payloads: &BTreeMap<String, Vec<u8>>) -> Result<(), RuntimeError> {
    let mut prev_index: Option<u64> = None;
    let mut prev_term: Option<u64> = None;
    for entry in entries {
        if entry.index == 0 || entry.term == 0 {
            return Err(RuntimeError::Storage(format!(
                "invalid log entry with zero index/term: index={} term={}",
                entry.index, entry.term
            )));
        }
        if let Some(prev) = prev_index
            && entry.index <= prev
        {
            return Err(RuntimeError::Storage(format!(
                "non-monotonic log batch index: {} followed by {}",
                prev, entry.index
            )));
        }
        if let Some(prev_t) = prev_term
            && entry.term < prev_t
        {
            return Err(RuntimeError::Storage(format!(
                "non-monotonic log batch term at index {}: {} followed by {}",
                entry.index, prev_t, entry.term
            )));
        }
        if !entry.is_leader_noop()
            && let Some(bytes) = payloads.get(&entry.command_ref)
        {
            let actual = content_ref_bytes(bytes);
            if actual != entry.command_ref {
                return Err(RuntimeError::Storage(format!(
                    "tampered command payload for index {}: expected {}, got {}",
                    entry.index, entry.command_ref, actual
                )));
            }
        }
        prev_index = Some(entry.index);
        prev_term = Some(entry.term);
    }
    Ok(())
}

fn validate_term_monotonicity(
    meta: &redb::Table<'_, &str, &[u8]>,
    next: &PersistedHardState,
) -> Result<(), RuntimeError> {
    let Some(existing_guard) = meta
        .get(KEY_HARD_STATE)
        .map_err(|error| RuntimeError::Storage(format!("read existing hard_state: {error}")))?
    else {
        return Ok(());
    };
    let existing: PersistedHardState = serde_json::from_slice(existing_guard.value())
        .map_err(|error| RuntimeError::Storage(format!("decode existing hard_state: {error}")))?;

    if next.current_term < existing.current_term {
        return Err(RuntimeError::Storage(format!(
            "TermFence violation: non-monotonic term regression from {} to {}",
            existing.current_term, next.current_term
        )));
    }
    Ok(())
}

fn validate_hard_state_monotonicity(
    meta: &redb::Table<'_, &str, &[u8]>,
    next: &PersistedHardState,
) -> Result<(), RuntimeError> {
    let Some(existing_guard) = meta
        .get(KEY_HARD_STATE)
        .map_err(|error| RuntimeError::Storage(format!("read existing hard_state: {error}")))?
    else {
        return Ok(());
    };
    let existing: PersistedHardState = serde_json::from_slice(existing_guard.value())
        .map_err(|error| RuntimeError::Storage(format!("decode existing hard_state: {error}")))?;

    if next.current_term < existing.current_term {
        return Err(RuntimeError::Storage(format!(
            "TermFence violation: non-monotonic term regression from {} to {}",
            existing.current_term, next.current_term
        )));
    }
    if next.current_term == existing.current_term
        && let Some(ref prior_vote) = existing.voted_for
        && next.voted_for.as_ref() != Some(prior_vote)
    {
        return Err(RuntimeError::Storage(format!(
            "Raft §5.2 violation: conflicting voted_for change in term {} ({:?} -> {:?})",
            next.current_term, existing.voted_for, next.voted_for
        )));
    }
    if next.highest_fencing_token < existing.highest_fencing_token {
        return Err(RuntimeError::Storage(format!(
            "TermFence violation: fencing token regression from {} to {}",
            existing.highest_fencing_token, next.highest_fencing_token
        )));
    }
    if next.current_term == existing.current_term
        && let (Some(prev_tok), Some(next_tok)) = (existing.term_fencing_token, next.term_fencing_token)
        && next_tok < prev_tok
    {
        return Err(RuntimeError::Storage(format!(
            "TermFence violation: term fencing token regression in term {} from {prev_tok} to {next_tok}",
            next.current_term
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::io::Read;
    use std::io::Seek;
    use std::io::Write;

    use molten_raft_core::model::ReplicaSnapshot;
    use redb::Database;

    use super::KEY_SNAPSHOT_BYTES;
    use super::META_TABLE;
    use super::PersistedHardState;
    use super::RedbRaftStore;
    use crate::identity::content_ref_bytes;

    fn sample_snapshot(index: u64, bytes: &[u8]) -> ReplicaSnapshot {
        ReplicaSnapshot {
            snapshot_ref: format!("snap:{index}"),
            group_binding_ref: "group:test".to_owned(),
            membership_ref: "member:test".to_owned(),
            config_epoch: 1,
            fencing_epoch: 1,
            last_included_index: index,
            last_included_term: 1,
            application_state_ref: content_ref_bytes(bytes),
            completed_requests: BTreeMap::new(),
        }
    }

    #[test]
    fn has_persisted_state_checks_hard_state_without_loading_snapshot() -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::tempdir()?;
        assert!(!RedbRaftStore::has_persisted_state(dir.path())?);

        {
            let _store = RedbRaftStore::open(dir.path())?;
        }
        assert!(!RedbRaftStore::has_persisted_state(dir.path())?);

        {
            let store = RedbRaftStore::open(dir.path())?;
            let bytes = vec![0xAB; 512 * 1024];
            let snapshot = sample_snapshot(1, &bytes);
            let hard_state = PersistedHardState {
                current_term: 1,
                commit_index: 1,
                last_applied: 1,
                ..PersistedHardState::default()
            };
            store.persist_snapshot(&snapshot, &bytes, false, &hard_state)?;
        }
        assert!(RedbRaftStore::has_persisted_state(dir.path())?);

        // Corrupt snapshot bytes so `load()` would fail, proving `has_persisted_state`
        // only inspects `KEY_HARD_STATE` and never loads snapshot bytes.
        {
            let db = Database::open(dir.path().join("raft.redb"))?;
            let write = db.begin_write()?;
            {
                let mut meta = write.open_table(META_TABLE)?;
                let _ = meta.insert(KEY_SNAPSHOT_BYTES, b"corrupted".as_slice())?;
            }
            write.commit()?;
        }
        assert!(RedbRaftStore::has_persisted_state(dir.path())?);

        let store = RedbRaftStore::open(dir.path())?;
        assert!(store.load().is_err());
        Ok(())
    }

    #[test]
    fn persist_snapshot_compacts_redb_file_size() -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::tempdir()?;
        let store = RedbRaftStore::open(dir.path())?;

        let payload_len = 2 * 1024 * 1024;
        let iterations = 12u64;
        for i in 1..=iterations {
            let bytes = vec![u8::try_from(i)?; payload_len];
            let snapshot = sample_snapshot(i, &bytes);
            let hard_state = PersistedHardState {
                current_term: 1,
                commit_index: i,
                last_applied: i,
                ..PersistedHardState::default()
            };
            store.persist_snapshot(&snapshot, &bytes, false, &hard_state)?;
        }
        drop(store);

        let db_size = std::fs::metadata(dir.path().join("raft.redb"))?.len();
        let max_expected_bytes = 12 * 1024 * 1024;
        assert!(
            db_size < max_expected_bytes,
            "expected compacted raft.redb to stay below {max_expected_bytes} bytes, got {db_size} bytes"
        );
        Ok(())
    }

    #[test]
    fn load_metadata_defers_blob_reads_and_on_demand_loaders_verify_blake3() -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::tempdir()?;
        let store = RedbRaftStore::open(dir.path())?;

        let snap_bytes = vec![0x5A; 256 * 1024];
        let seed_bytes = vec![0xA5; 128 * 1024];
        let seed_ref = content_ref_bytes(&seed_bytes);
        let snapshot = sample_snapshot(7, &snap_bytes);
        let hard_state = PersistedHardState {
            current_term: 2,
            commit_index: 7,
            last_applied: 7,
            seeded: true,
            ..PersistedHardState::default()
        };

        store.save_genesis_seed_parts(7, 2, &seed_ref, &seed_bytes, &hard_state)?;
        store.persist_snapshot(&snapshot, &snap_bytes, false, &hard_state)?;

        let meta = store.load_metadata()?;
        assert!(meta.has_genesis_seed);
        assert_eq!(meta.snapshot.as_ref().map(|s| s.last_included_index), Some(7));
        assert_eq!(store.load_snapshot_bytes()?, Some(snap_bytes));
        let loaded_seed = store.load_genesis_seed()?.ok_or("genesis seed missing")?;
        assert_eq!(loaded_seed.snapshot_index, 7);
        assert_eq!(loaded_seed.application_state_ref, seed_ref);
        assert_eq!(loaded_seed.bytes, seed_bytes);

        drop(store);
        {
            let db = Database::open(dir.path().join("raft.redb"))?;
            let write = db.begin_write()?;
            {
                let mut meta_tbl = write.open_table(META_TABLE)?;
                let _ = meta_tbl.insert(KEY_SNAPSHOT_BYTES, b"tampered".as_slice())?;
            }
            write.commit()?;
        }

        let reopened = RedbRaftStore::open(dir.path())?;
        // Metadata load checks key consistency without reading/hashing the blob.
        assert!(reopened.load_metadata()?.snapshot.is_some());
        // On-demand blob load fails closed on BLAKE3 mismatch.
        assert!(reopened.load_snapshot_bytes().is_err());
        Ok(())
    }

    #[test]
    fn has_persisted_state_repairs_unclean_redb_shutdown() -> Result<(), Box<dyn std::error::Error>> {
        // Redb v4 super-header layout: 9-byte magic followed by the god byte at offset 9.
        const REDB_GOD_BYTE_OFFSET: u64 = 9;
        const REDB_RECOVERY_REQUIRED_BIT: u8 = 0x02;
        const REDB_TWO_PHASE_COMMIT_BIT: u8 = 0x04;

        let dir = tempfile::tempdir()?;
        let expected_hard_state = PersistedHardState {
            current_term: 7,
            voted_for: Some("voter-aspen1".to_owned()),
            commit_index: 42,
            last_applied: 42,
            highest_fencing_token: 9,
            seeded: true,
            applied_commits: 42,
            ..PersistedHardState::default()
        };
        {
            let store = RedbRaftStore::open(dir.path())?;
            store.save_hard_state(&expected_hard_state)?;
        }

        // Simulate an unclean shutdown (crash or ENOSPC mid-transaction) by marking the
        // Redb god byte as needing crash recovery.
        let db_path = dir.path().join("raft.redb");
        {
            let mut file = std::fs::OpenOptions::new().read(true).write(true).open(&db_path)?;
            let _ = file.seek(std::io::SeekFrom::Start(REDB_GOD_BYTE_OFFSET))?;
            let mut god_byte = 0u8;
            file.read_exact(std::slice::from_mut(&mut god_byte))?;
            god_byte |= REDB_RECOVERY_REQUIRED_BIT;
            god_byte &= !REDB_TWO_PHASE_COMMIT_BIT;
            let _ = file.seek(std::io::SeekFrom::Start(REDB_GOD_BYTE_OFFSET))?;
            file.write_all(std::slice::from_ref(&god_byte))?;
            file.sync_all()?;
        }

        // Confirm `open_read_only` actually fails with `RepairAborted` before probing.
        let read_only_probe =
            Database::builder().set_cache_size(super::PROBE_REDB_CACHE_BYTES).open_read_only(&db_path);
        assert!(
            matches!(read_only_probe, Err(redb::DatabaseError::RepairAborted)),
            "expected open_read_only to return DatabaseError::RepairAborted on unclean shutdown"
        );

        // `has_persisted_state` must fall back to read-write open, repair cleanly, and report true.
        assert!(RedbRaftStore::has_persisted_state(dir.path())?);

        // Subsequent open and load must recover the exact persisted hard state with zero data loss.
        let recovered = RedbRaftStore::open(dir.path())?;
        let loaded = recovered.load()?;
        assert_eq!(loaded.hard_state, Some(expected_hard_state));
        Ok(())
    }

    #[test]
    fn has_persisted_state_fails_closed_on_corrupt_redb_file() -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::tempdir()?;
        let db_path = dir.path().join("raft.redb");
        std::fs::write(&db_path, vec![0xDE; 512])?;

        let read_only_probe =
            Database::builder().set_cache_size(super::PROBE_REDB_CACHE_BYTES).open_read_only(&db_path);
        assert!(
            matches!(read_only_probe, Err(redb::DatabaseError::Storage(_))),
            "expected corrupt magic/header to return DatabaseError::Storage"
        );

        let probe_result = RedbRaftStore::has_persisted_state(dir.path());
        assert!(
            matches!(probe_result, Err(crate::node::RuntimeError::Storage(_))),
            "expected has_persisted_state to fail closed on corrupt raft.redb"
        );
        Ok(())
    }

    #[test]
    fn atomic_group_commit_persists_hard_state_log_and_snapshot_in_one_txn_and_survives_reopen()
    -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::tempdir()?;
        let p1 = b"cmd-payload-1".to_vec();
        let p2 = b"cmd-payload-2".to_vec();
        let ref1 = content_ref_bytes(&p1);
        let ref2 = content_ref_bytes(&p2);
        let mut payloads = BTreeMap::new();
        payloads.insert(ref1.clone(), p1.clone());
        payloads.insert(ref2.clone(), p2.clone());

        let entries = vec![
            molten_raft_core::model::ReplicatedEntry {
                index: 1,
                term: 2,
                request_ref: crate::identity::labeled_ref("req", "1"),
                command_ref: ref1.clone(),
                command_schema_ref: crate::identity::labeled_ref("schema", "kv.v1"),
            },
            molten_raft_core::model::ReplicatedEntry {
                index: 2,
                term: 2,
                request_ref: crate::identity::labeled_ref("req", "2"),
                command_ref: ref2.clone(),
                command_schema_ref: crate::identity::labeled_ref("schema", "kv.v1"),
            },
        ];
        let hard = PersistedHardState {
            current_term: 2,
            voted_for: Some("voter-a".to_owned()),
            commit_index: 2,
            last_applied: 0,
            highest_fencing_token: (2u64 << 32) | 1,
            seeded: true,
            ..PersistedHardState::default()
        };

        {
            let store = RedbRaftStore::open(dir.path())?;
            assert_eq!(store.commit_count(), 0);
            let commits = store.commit_batch(&super::RaftStepBatch {
                truncate_from: None,
                entries: &entries,
                payloads: &payloads,
                snapshot: None,
                hard_state: Some(&hard),
            })?;
            assert_eq!(commits, 1, "entries + hard_state + commit must commit in 1 single Redb txn");
            assert_eq!(store.commit_count(), 1);
        }

        // Reopen from disk and verify full state survived atomically.
        let reopened = RedbRaftStore::open(dir.path())?;
        let loaded = reopened.load()?;
        assert_eq!(loaded.hard_state, Some(hard.clone()));
        assert_eq!(loaded.log.len(), 2);
        assert_eq!(loaded.payloads.get(&ref1), Some(&p1));
        assert_eq!(loaded.payloads.get(&ref2), Some(&p2));

        // Second atomic batch: install snapshot covering index 1 while appending index 3 & advancing term
        // 3.
        let p3 = b"cmd-payload-3".to_vec();
        let ref3 = content_ref_bytes(&p3);
        let mut payloads2 = BTreeMap::new();
        payloads2.insert(ref3.clone(), p3.clone());
        let entry3 = vec![molten_raft_core::model::ReplicatedEntry {
            index: 3,
            term: 3,
            request_ref: crate::identity::labeled_ref("req", "3"),
            command_ref: ref3.clone(),
            command_schema_ref: crate::identity::labeled_ref("schema", "kv.v1"),
        }];
        let snap_bytes = b"snapshot-at-idx-1".to_vec();
        let snap = sample_snapshot(1, &snap_bytes);
        let hard3 = PersistedHardState {
            current_term: 3,
            voted_for: Some("voter-b".to_owned()),
            commit_index: 3,
            last_applied: 2,
            highest_fencing_token: (3u64 << 32) | 3,
            seeded: true,
            ..PersistedHardState::default()
        };
        let commits2 = reopened.persist_step_atomic(&super::RaftStepBatch {
            truncate_from: None,
            entries: &entry3,
            payloads: &payloads2,
            snapshot: Some(super::AtomicSnapshotWrite {
                snapshot: &snap,
                bytes: &snap_bytes,
                retain_suffix: true,
            }),
            hard_state: Some(&hard3),
        })?;
        assert_eq!(commits2, 1);

        drop(reopened);
        let final_store = RedbRaftStore::open(dir.path())?;
        let final_loaded = final_store.load()?;
        assert_eq!(final_loaded.hard_state, Some(hard3));
        assert_eq!(final_loaded.snapshot.as_ref().map(|(s, _)| s.last_included_index), Some(1));
        assert_eq!(final_loaded.log.iter().map(|e| e.index).collect::<Vec<_>>(), vec![2, 3]);
        assert!(final_loaded.payloads.get(&ref1).is_none(), "compacted payload for idx 1 must be pruned");
        assert_eq!(final_loaded.payloads.get(&ref3), Some(&p3));
        Ok(())
    }

    #[test]
    fn atomic_group_commit_rejects_term_regression_double_vote_and_tampered_batches()
    -> Result<(), Box<dyn std::error::Error>> {
        let store = RedbRaftStore::in_memory()?;
        let p1 = b"valid-entry-1".to_vec();
        let ref1 = content_ref_bytes(&p1);
        let mut payloads = BTreeMap::new();
        payloads.insert(ref1.clone(), p1);
        let entry1 = vec![molten_raft_core::model::ReplicatedEntry {
            index: 1,
            term: 5,
            request_ref: crate::identity::labeled_ref("req", "1"),
            command_ref: ref1.clone(),
            command_schema_ref: crate::identity::labeled_ref("schema", "kv.v1"),
        }];
        let hard_t5 = PersistedHardState {
            current_term: 5,
            voted_for: Some("voter-a".to_owned()),
            commit_index: 1,
            last_applied: 0,
            highest_fencing_token: (5u64 << 32) | 1,
            term_fencing_token: Some((5u64 << 32) | 1),
            ..PersistedHardState::default()
        };
        let _ = store.persist_step_atomic(&super::RaftStepBatch {
            truncate_from: None,
            entries: &entry1,
            payloads: &payloads,
            snapshot: None,
            hard_state: Some(&hard_t5),
        })?;
        let baseline_commits = store.commit_count();

        // 1. Reject non-monotonic term regression (term 4 < 5).
        let regressed_term = PersistedHardState {
            current_term: 4,
            ..hard_t5.clone()
        };
        assert!(
            store
                .persist_step_atomic(&super::RaftStepBatch {
                    truncate_from: None,
                    entries: &[],
                    payloads: &BTreeMap::new(),
                    snapshot: None,
                    hard_state: Some(&regressed_term),
                })
                .is_err(),
            "term regression must fail closed"
        );

        // 2. Reject conflicting double-vote in same term 5.
        let double_vote = PersistedHardState {
            voted_for: Some("voter-b".to_owned()),
            ..hard_t5.clone()
        };
        assert!(
            store
                .persist_step_atomic(&super::RaftStepBatch {
                    truncate_from: None,
                    entries: &[],
                    payloads: &BTreeMap::new(),
                    snapshot: None,
                    hard_state: Some(&double_vote),
                })
                .is_err(),
            "same-term double-vote must fail closed"
        );

        // 3. Reject fencing-token regression (TermFence).
        let regressed_fence = PersistedHardState {
            highest_fencing_token: (4u64 << 32) | 1,
            ..hard_t5.clone()
        };
        assert!(
            store
                .persist_step_atomic(&super::RaftStepBatch {
                    truncate_from: None,
                    entries: &[],
                    payloads: &BTreeMap::new(),
                    snapshot: None,
                    hard_state: Some(&regressed_fence),
                })
                .is_err(),
            "TermFence regression must fail closed"
        );

        // 4. Reject commit_index > durable log index (W7 invariant).
        let over_commit = PersistedHardState {
            commit_index: 99,
            ..hard_t5.clone()
        };
        assert!(
            store
                .persist_step_atomic(&super::RaftStepBatch {
                    truncate_from: None,
                    entries: &[],
                    payloads: &BTreeMap::new(),
                    snapshot: None,
                    hard_state: Some(&over_commit),
                })
                .is_err(),
            "commit_index beyond durable log must fail closed"
        );

        // 5. Reject tampered command payload digest.
        let mut tampered_payloads = BTreeMap::new();
        tampered_payloads.insert(ref1.clone(), b"corrupted-bytes".to_vec());
        let entry2 = vec![molten_raft_core::model::ReplicatedEntry {
            index: 2,
            term: 5,
            request_ref: crate::identity::labeled_ref("req", "2"),
            command_ref: ref1.clone(),
            command_schema_ref: crate::identity::labeled_ref("schema", "kv.v1"),
        }];
        assert!(
            store
                .persist_step_atomic(&super::RaftStepBatch {
                    truncate_from: None,
                    entries: &entry2,
                    payloads: &tampered_payloads,
                    snapshot: None,
                    hard_state: Some(&hard_t5),
                })
                .is_err(),
            "tampered payload digest must fail closed"
        );

        // 6. Reject non-monotonic log entry indices in batch.
        let bad_order = vec![
            molten_raft_core::model::ReplicatedEntry::leader_noop(3, 5),
            molten_raft_core::model::ReplicatedEntry::leader_noop(2, 5),
        ];
        assert!(
            store
                .persist_step_atomic(&super::RaftStepBatch {
                    truncate_from: None,
                    entries: &bad_order,
                    payloads: &BTreeMap::new(),
                    snapshot: None,
                    hard_state: Some(&hard_t5),
                })
                .is_err(),
            "non-monotonic log batch must fail closed"
        );

        // Prior persisted state must remain completely untouched with zero extra commits!
        assert_eq!(store.commit_count(), baseline_commits);
        let loaded = store.load()?;
        assert_eq!(loaded.hard_state, Some(hard_t5));
        assert_eq!(loaded.log.len(), 1);
        Ok(())
    }
}
