//! Redb persistence of a control-registry runtime: its log entries, snapshots, client sessions and
//! receipts, each stored as canonical packed bytes under its content ref.

use redb::ReadableDatabase;
use redb::ReadableTableMetadata;

type Path = std::path::Path;
type Database = redb::Database;
type Table<'txn> = redb::Table<'txn, &'static str, &'static [u8]>;
type TableDefinition = redb::TableDefinition<'static, &'static str, &'static [u8]>;

const STORE_FILE: &str = "control-registry.redb";
const STORE_LOGS: TableDefinition = TableDefinition::new("raft_control_logs_v1");
const STORE_SNAPSHOTS: TableDefinition = TableDefinition::new("raft_control_snapshots_v1");
const STORE_SESSIONS: TableDefinition = TableDefinition::new("raft_control_sessions_v1");
const STORE_RECEIPTS: TableDefinition = TableDefinition::new("raft_control_receipts_v1");

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ControlRegistryStoreStatus {
    pub log_count: u64,
    pub snapshot_count: u64,
    pub session_count: u64,
    pub receipt_count: u64,
}

pub fn persist_control_registry(
    root: &Path,
    runtime: &molten_coordination_core::roster::ControlRegistryRuntime,
    snapshot: &molten_coordination_core::roster::RaftSnapshot,
) -> molten_node_host::error::Result<()> {
    debug_assert!(!snapshot.snapshot_ref.is_empty());
    debug_assert!(!runtime.manifest.manifest_ref.is_empty());
    let db = ensure_store_tables(root)?;
    let write_txn = db.begin_write().map_err(store_error)?;
    {
        let mut logs = write_txn.open_table(STORE_LOGS).map_err(store_error)?;
        for entry in &runtime.log_entries {
            insert(&mut logs, &entry.entry_ref, &molten_preserves_core::writer::encode_canonical(&entry.value))?;
        }
    }
    {
        let mut snapshots = write_txn.open_table(STORE_SNAPSHOTS).map_err(store_error)?;
        insert(
            &mut snapshots,
            &snapshot.snapshot_ref,
            &molten_preserves_core::writer::encode_canonical(&snapshot.value),
        )?;
    }
    {
        let mut sessions = write_txn.open_table(STORE_SESSIONS).map_err(store_error)?;
        for session in &runtime.state.client_sessions {
            insert(
                &mut sessions,
                &session.result_command_ref,
                &molten_preserves_core::writer::encode_canonical(
                    &molten_coordination_core::roster::session_record_value(session),
                ),
            )?;
        }
    }
    {
        let mut receipts = write_txn.open_table(STORE_RECEIPTS).map_err(store_error)?;
        persist_receipts(&mut receipts, runtime)?;
    }
    write_txn.commit().map_err(store_error)
}

fn persist_receipts(
    receipts: &mut Table<'_>,
    runtime: &molten_coordination_core::roster::ControlRegistryRuntime,
) -> molten_node_host::error::Result<()> {
    for receipt in &runtime.registry_receipts {
        insert(receipts, &receipt.receipt_ref, &molten_preserves_core::writer::encode_canonical(&receipt.value))?;
    }
    for receipt in &runtime.commit_receipts {
        insert(receipts, &receipt.receipt_ref, &molten_preserves_core::writer::encode_canonical(&receipt.value))?;
    }
    for receipt in &runtime.predicate_receipts {
        insert(receipts, &receipt.predicate_ref, &molten_preserves_core::writer::encode_canonical(&receipt.value))?;
    }
    Ok(())
}

fn insert(table: &mut Table<'_>, key: &str, bytes: &[u8]) -> molten_node_host::error::Result<()> {
    table.insert(key, bytes).map(drop).map_err(store_error)
}

pub fn control_registry_store_status(root: &Path) -> molten_node_host::error::Result<ControlRegistryStoreStatus> {
    let db = ensure_store_tables(root)?;
    let read_txn = db.begin_read().map_err(store_error)?;
    let count = |table: TableDefinition| -> molten_node_host::error::Result<u64> {
        read_txn.open_table(table).map_err(store_error)?.len().map_err(store_error)
    };
    Ok(ControlRegistryStoreStatus {
        log_count: count(STORE_LOGS)?,
        snapshot_count: count(STORE_SNAPSHOTS)?,
        session_count: count(STORE_SESSIONS)?,
        receipt_count: count(STORE_RECEIPTS)?,
    })
}

fn ensure_store_tables(root: &Path) -> molten_node_host::error::Result<Database> {
    std::fs::create_dir_all(root).map_err(molten_node_host::error::Failure::from)?;
    let db = Database::create(root.join(STORE_FILE)).map_err(store_error)?;
    let write_txn = db.begin_write().map_err(store_error)?;
    for table in [STORE_LOGS, STORE_SNAPSHOTS, STORE_SESSIONS, STORE_RECEIPTS] {
        write_txn.open_table(table).map_err(store_error)?;
    }
    write_txn.commit().map_err(store_error)?;
    Ok(db)
}

fn store_error(error: impl std::fmt::Display) -> molten_node_host::error::Failure {
    molten_node_host::error::Failure::invalid_harness(format!("control registry redb store error: {error}"))
}
