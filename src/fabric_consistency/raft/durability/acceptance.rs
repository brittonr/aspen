//! The durable fast-acceptance table of the default-off consensus fast path.
//!
//! One Redb file in the replica's storage namespace, opened only by a started fast-path shell: a
//! base-only, fallback, or denied acceleration never creates it. The table holds the opaque
//! canonical acceptance records of one acceleration view, each committed durably before the replica
//! may acknowledge it, plus the view they belong to. Installing the next view clears the previous
//! view's records, so the table never holds more than one view's bounded record set.

use redb::ReadableDatabase;
use redb::ReadableTable;

/// The table's file in the replica's storage namespace.
pub const FAST_ACCEPTANCE_DATABASE_FILE: &str = "fastpath-acceptance.redb";
/// The most acceptance records one view may hold.
pub const MAX_FAST_ACCEPTANCE_RECORDS: u64 = 4_096;
/// The largest canonical acceptance record the table stores.
pub const MAX_FAST_ACCEPTANCE_RECORD_BYTES: usize = 65_536;

const RECORD_TABLE: redb::TableDefinition<u64, &[u8]> = redb::TableDefinition::new("fastpath_acceptance_records_v1");
const VIEW_TABLE: redb::TableDefinition<&str, u64> = redb::TableDefinition::new("fastpath_acceptance_view_v1");
const VIEW_KEY: &str = "acceleration-view";
const FIRST_SEQUENCE: u64 = 1;

/// The durable records of one acceleration view, in append order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FastViewRecords {
    pub view: u64,
    /// `(sequence, durability ref, canonical record bytes)` in append order.
    pub records: Vec<(u64, String, Vec<u8>)>,
}

pub struct FastViewTable {
    database: redb::Database,
}

impl std::fmt::Debug for FastViewTable {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("FastViewTable").finish_non_exhaustive()
    }
}

fn storage_failure(context: &str, error: impl std::fmt::Display) -> crate::failures::Failure {
    crate::failures::Failure::classified(
        crate::failures::FailureClass::StorageFailure,
        format!("fast-acceptance table {context}: {error}"),
    )
}

fn database_path() -> crate::failures::Result<molten_node_host::node_state::RelativePath> {
    molten_node_host::node_state::RelativePath::parse(FAST_ACCEPTANCE_DATABASE_FILE)
}

struct RecordSlot {
    view: u64,
    sequence: u64,
}

/// The durability ref of one committed record: its view, sequence, and content.
fn record_digest_ref(slot: RecordSlot, bytes: &[u8]) -> crate::failures::Result<String> {
    crate::codec::canonical_hash(&crate::codec::record("fastpath-acceptance-durable-v1", vec![
        crate::codec::u64_value(slot.view),
        crate::codec::u64_value(slot.sequence),
        crate::codec::string(crate::codec::content_ref_from_bytes(bytes)),
    ]))
}

impl FastViewTable {
    /// Open or create the table in the replica's storage namespace.
    // r[impl molten.consensus.fast_path_acceleration.recovery]
    pub fn open(storage: &molten_node_host::node_state::Scope) -> crate::failures::Result<Self> {
        if storage.kind() != molten_node_host::node_state::NamespaceKind::Storage {
            return Err(crate::failures::Failure::invalid_harness(
                "fast-acceptance table requires the storage namespace",
            ));
        }
        let file = storage.open_database_file(&database_path()?)?;
        let database = redb::Database::builder().create_file(file).map_err(|error| storage_failure("open", error))?;
        let write = database.begin_write().map_err(|error| storage_failure("begin", error))?;
        {
            write.open_table(RECORD_TABLE).map_err(|error| storage_failure("records", error))?;
            let mut view = write.open_table(VIEW_TABLE).map_err(|error| storage_failure("view", error))?;
            let is_fresh = view.get(VIEW_KEY).map_err(|error| storage_failure("view read", error))?.is_none();
            if is_fresh {
                view.insert(VIEW_KEY, 0).map_err(|error| storage_failure("view init", error))?;
            }
        }
        write.commit().map_err(|error| storage_failure("commit", error))?;
        debug_assert_eq!(storage.kind(), molten_node_host::node_state::NamespaceKind::Storage);
        debug_assert!(Self::exists(storage).unwrap_or(true));
        Ok(Self { database })
    }

    /// Whether the table's file exists in `storage`: false until a started fast path opens it.
    pub fn exists(storage: &molten_node_host::node_state::Scope) -> crate::failures::Result<bool> {
        storage.try_exists(&database_path()?)
    }

    /// The view and its durable records, in append order.
    pub fn load(&self) -> crate::failures::Result<FastViewRecords> {
        let read = self.database.begin_read().map_err(|error| storage_failure("begin read", error))?;
        let view_table = read.open_table(VIEW_TABLE).map_err(|error| storage_failure("view", error))?;
        let view = view_table
            .get(VIEW_KEY)
            .map_err(|error| storage_failure("view read", error))?
            .map_or(0, |guard| guard.value());
        let table = read.open_table(RECORD_TABLE).map_err(|error| storage_failure("records", error))?;
        let records = table
            .iter()
            .map_err(|error| storage_failure("iterate", error))?
            .map(|entry| {
                let (sequence, bytes) = entry.map_err(|error| storage_failure("record read", error))?;
                let bytes = bytes.value().to_vec();
                Ok((
                    sequence.value(),
                    record_digest_ref(
                        RecordSlot {
                            view,
                            sequence: sequence.value(),
                        },
                        &bytes,
                    )?,
                    bytes,
                ))
            })
            .collect::<crate::failures::Result<Vec<_>>>()?;
        debug_assert!(u64::try_from(records.len()).is_ok_and(|count| count <= MAX_FAST_ACCEPTANCE_RECORDS));
        debug_assert!(records.windows(2).all(|pair| pair[0].0 < pair[1].0));
        Ok(FastViewRecords { view, records })
    }

    /// Commit one record of `view` durably and return its durability ref. A record of another view,
    /// an oversized record, or one past the view's record bound is refused and nothing is written.
    // r[impl molten.consensus.fast_path_acceleration.recovery]
    pub fn append(&mut self, view: u64, bytes: &[u8]) -> crate::failures::Result<String> {
        if bytes.is_empty() || bytes.len() > MAX_FAST_ACCEPTANCE_RECORD_BYTES {
            return Err(crate::failures::Failure::invalid_harness("fast-acceptance record is empty or oversized"));
        }
        let write = self.database.begin_write().map_err(|error| storage_failure("begin", error))?;
        let sequence = {
            let view_table = write.open_table(VIEW_TABLE).map_err(|error| storage_failure("view", error))?;
            let stored = view_table.get(VIEW_KEY).map_err(|error| storage_failure("view read", error))?;
            if stored.map(|guard| guard.value()) != Some(view) {
                return Err(crate::failures::Failure::invalid_harness(
                    "fast-acceptance record names a view the table has not installed",
                ));
            }
            let mut table = write.open_table(RECORD_TABLE).map_err(|error| storage_failure("records", error))?;
            let last = table.last().map_err(|error| storage_failure("last", error))?.map(|(key, _)| key.value());
            let sequence = last.map_or(FIRST_SEQUENCE, |last| last.saturating_add(1));
            if sequence > MAX_FAST_ACCEPTANCE_RECORDS {
                return Err(crate::failures::Failure::invalid_harness("fast-acceptance table is at its record bound"));
            }
            table.insert(sequence, bytes).map_err(|error| storage_failure("insert", error))?;
            sequence
        };
        write.commit().map_err(|error| storage_failure("commit", error))?;
        debug_assert!(sequence >= FIRST_SEQUENCE);
        debug_assert!(sequence <= MAX_FAST_ACCEPTANCE_RECORDS);
        record_digest_ref(RecordSlot { view, sequence }, bytes)
    }

    /// Install `view`: clear the previous view's records and record the new view, in one commit.
    pub fn install(&mut self, view: u64) -> crate::failures::Result<()> {
        let write = self.database.begin_write().map_err(|error| storage_failure("begin", error))?;
        write.delete_table(RECORD_TABLE).map_err(|error| storage_failure("clear", error))?;
        {
            write.open_table(RECORD_TABLE).map_err(|error| storage_failure("records", error))?;
            let mut view_table = write.open_table(VIEW_TABLE).map_err(|error| storage_failure("view", error))?;
            view_table.insert(VIEW_KEY, view).map_err(|error| storage_failure("view write", error))?;
        }
        write.commit().map_err(|error| storage_failure("commit", error))
    }
}
