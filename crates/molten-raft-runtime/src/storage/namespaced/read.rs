//! Read and BLAKE3-verified recovery for [`super::namespaced::GroupNamespaceStore`].
// r[impl molten.consensus.dynamic_membership_and_multiraft]

use redb::ReadableDatabase;
use redb::ReadableTable;
use redb::ReadableTableMetadata;

const MAX_PERSISTED_GROUP_LOG_ENTRIES: usize = 65_536;
const MAX_PERSISTED_GROUP_PAYLOADS: usize = 65_536;
const MAX_PERSISTED_GROUP_CONFIG_ENTRIES: usize = 65_536;

type LoadedMetaState = (
    Option<crate::storage::PersistedHardState>,
    Option<(molten_raft_core::model::ReplicaSnapshot, Vec<u8>)>,
    Option<molten_raft_core::reconfig::SnapshotConfigBoundary>,
);

impl super::GroupNamespaceStore {
    /// Load and BLAKE3-verify all persisted state for this single group namespace.
    pub fn load_group_state(&self) -> Result<super::LoadedGroupState, crate::member::NodeError> {
        let db = crate::storage::lock_redb(&self.db, "multiraft redb")?;
        let read = db
            .begin_read()
            .map_err(|err| crate::member::NodeError::Storage(format!("begin group read: {err}")))?;
        let (hard_state, snapshot, snapshot_config) = self.load_meta_state(&read)?;
        let log = self.load_log_entries(&read)?;
        let payloads = self.load_payloads(&read)?;
        let config_entries = self.load_config_entries(&read)?;

        Ok(super::LoadedGroupState {
            routing_key: self.routing_key,
            hard_state,
            log,
            payloads,
            snapshot,
            snapshot_config,
            config_entries,
        })
    }

    fn load_meta_state(&self, read: &redb::ReadTransaction) -> Result<LoadedMetaState, crate::member::NodeError> {
        let meta = read
            .open_table(redb::TableDefinition::<&str, &[u8]>::new(&self.meta_table))
            .map_err(|err| crate::member::NodeError::Storage(format!("open group meta: {err}")))?;
        let hard_state = meta
            .get(crate::storage::KEY_HARD_STATE)
            .map_err(|err| crate::member::NodeError::Storage(format!("read hard_state: {err}")))?
            .map(|guard| {
                serde_json::from_slice::<crate::storage::PersistedHardState>(guard.value())
                    .map_err(|err| crate::member::NodeError::Storage(format!("decode hard_state: {err}")))
            })
            .transpose()?;
        let snapshot = match (
            meta.get(crate::storage::KEY_SNAPSHOT_META)
                .map_err(|err| crate::member::NodeError::Storage(format!("read snap meta: {err}")))?,
            meta.get(crate::storage::KEY_SNAPSHOT_BYTES)
                .map_err(|err| crate::member::NodeError::Storage(format!("read snap bytes: {err}")))?,
        ) {
            (Some(m), Some(b)) => {
                let stored: crate::storage::model::StoredSnapshot = serde_json::from_slice(m.value())
                    .map_err(|err| crate::member::NodeError::Storage(format!("decode snap meta: {err}")))?;
                let bytes = b.value().to_vec();
                if crate::naming::content_ref_bytes(&bytes) != stored.application_state_ref {
                    return Err(crate::member::NodeError::Storage("corrupted group snapshot bytes".to_owned()));
                }
                Some((molten_raft_core::model::ReplicaSnapshot::from(stored), bytes))
            }
            (None, None) => None,
            _ => {
                return Err(crate::member::NodeError::Storage("inconsistent group snapshot metadata/bytes".to_owned()));
            }
        };
        let snapshot_config = meta
            .get(super::KEY_SNAPSHOT_CONFIG)
            .map_err(|err| crate::member::NodeError::Storage(format!("read snapshot config: {err}")))?
            .map(|guard| {
                serde_json::from_slice::<super::codec::StoredSnapshotConfigBoundary>(guard.value())
                    .map(molten_raft_core::reconfig::SnapshotConfigBoundary::from)
                    .map_err(|err| crate::member::NodeError::Storage(format!("decode snapshot config: {err}")))
            })
            .transpose()?;
        debug_assert!(!self.meta_table.is_empty());
        debug_assert!(
            snapshot
                .as_ref()
                .is_none_or(|(s, b)| crate::naming::content_ref_bytes(b) == s.application_state_ref)
        );
        Ok((hard_state, snapshot, snapshot_config))
    }

    fn load_log_entries(
        &self,
        read: &redb::ReadTransaction,
    ) -> Result<Vec<molten_raft_core::model::ReplicatedEntry>, crate::member::NodeError> {
        let log_table = read
            .open_table(redb::TableDefinition::<u64, &[u8]>::new(&self.log_table))
            .map_err(|err| crate::member::NodeError::Storage(format!("open group log: {err}")))?;
        let raw_log_len =
            log_table.len().map_err(|err| crate::member::NodeError::Storage(format!("len group log: {err}")))?;
        let log_len = bounded_table_len(raw_log_len, MAX_PERSISTED_GROUP_LOG_ENTRIES, TableLabels {
            table: "group log table",
            unit: "entries",
        })?;
        let mut log = Vec::with_capacity(log_len);
        for row in log_table
            .iter()
            .map_err(|err| crate::member::NodeError::Storage(format!("iter group log: {err}")))?
        {
            if log.len() >= MAX_PERSISTED_GROUP_LOG_ENTRIES {
                return Err(crate::member::NodeError::Storage(format!(
                    "group log table exceeded maximum persisted entries ({MAX_PERSISTED_GROUP_LOG_ENTRIES})"
                )));
            }
            let (_, val) = row.map_err(|err| crate::member::NodeError::Storage(format!("read log row: {err}")))?;
            let stored: crate::storage::model::StoredEntry = serde_json::from_slice(val.value())
                .map_err(|err| crate::member::NodeError::Storage(format!("decode log entry: {err}")))?;
            log.push(molten_raft_core::model::ReplicatedEntry::from(stored));
        }
        debug_assert!(log.len() <= MAX_PERSISTED_GROUP_LOG_ENTRIES);
        debug_assert_eq!(log.len(), log_len);
        Ok(log)
    }

    fn load_payloads(
        &self,
        read: &redb::ReadTransaction,
    ) -> Result<std::collections::BTreeMap<String, Vec<u8>>, crate::member::NodeError> {
        let payload_table = read
            .open_table(redb::TableDefinition::<&str, &[u8]>::new(&self.payload_table))
            .map_err(|err| crate::member::NodeError::Storage(format!("open group payloads: {err}")))?;
        let raw_payload_len = payload_table
            .len()
            .map_err(|err| crate::member::NodeError::Storage(format!("len group payloads: {err}")))?;
        let payload_len = bounded_table_len(raw_payload_len, MAX_PERSISTED_GROUP_PAYLOADS, TableLabels {
            table: "group payload table",
            unit: "payloads",
        })?;
        let payloads: std::collections::BTreeMap<String, Vec<u8>> = payload_table
            .iter()
            .map_err(|err| crate::member::NodeError::Storage(format!("iter payloads: {err}")))?
            .enumerate()
            .map(|(idx, row)| {
                if idx >= MAX_PERSISTED_GROUP_PAYLOADS {
                    return Err(crate::member::NodeError::Storage(format!(
                        "group payload table exceeded maximum persisted payloads ({MAX_PERSISTED_GROUP_PAYLOADS})"
                    )));
                }
                let (k, v) =
                    row.map_err(|err| crate::member::NodeError::Storage(format!("read payload row: {err}")))?;
                let cmd_ref = k.value().to_owned();
                let bytes = v.value().to_vec();
                if crate::naming::content_ref_bytes(&bytes) != cmd_ref {
                    return Err(crate::member::NodeError::Storage(format!("corrupted group payload for {cmd_ref}")));
                }
                Ok((cmd_ref, bytes))
            })
            .collect::<Result<_, _>>()?;
        debug_assert!(payloads.len() <= MAX_PERSISTED_GROUP_PAYLOADS);
        debug_assert_eq!(payloads.len(), payload_len);
        Ok(payloads)
    }

    fn load_config_entries(
        &self,
        read: &redb::ReadTransaction,
    ) -> Result<Vec<molten_raft_core::reconfig::ConfigLogEntry>, crate::member::NodeError> {
        let config_table = read
            .open_table(redb::TableDefinition::<u64, &[u8]>::new(&self.config_table))
            .map_err(|err| crate::member::NodeError::Storage(format!("open group configs: {err}")))?;
        let raw_config_len = config_table
            .len()
            .map_err(|err| crate::member::NodeError::Storage(format!("len group configs: {err}")))?;
        let config_len = bounded_table_len(raw_config_len, MAX_PERSISTED_GROUP_CONFIG_ENTRIES, TableLabels {
            table: "group config table",
            unit: "entries",
        })?;
        let mut config_entries = Vec::with_capacity(config_len);
        for row in config_table
            .iter()
            .map_err(|err| crate::member::NodeError::Storage(format!("iter configs: {err}")))?
        {
            if config_entries.len() >= MAX_PERSISTED_GROUP_CONFIG_ENTRIES {
                return Err(crate::member::NodeError::Storage(format!(
                    "group config table exceeded maximum persisted entries ({MAX_PERSISTED_GROUP_CONFIG_ENTRIES})"
                )));
            }
            let (_, val) = row.map_err(|err| crate::member::NodeError::Storage(format!("read config row: {err}")))?;
            let stored: super::codec::StoredConfigLogEntry = serde_json::from_slice(val.value())
                .map_err(|err| crate::member::NodeError::Storage(format!("decode config entry: {err}")))?;
            config_entries.push(molten_raft_core::reconfig::ConfigLogEntry::from(stored));
        }
        debug_assert!(config_entries.len() <= MAX_PERSISTED_GROUP_CONFIG_ENTRIES);
        debug_assert_eq!(config_entries.len(), config_len);
        Ok(config_entries)
    }
}

#[derive(Clone, Copy)]
struct TableLabels<'a> {
    table: &'a str,
    unit: &'a str,
}

fn bounded_table_len(
    raw_len: u64,
    max_rows: usize,
    labels: TableLabels<'_>,
) -> Result<usize, crate::member::NodeError> {
    let TableLabels { table, unit } = labels;
    let len = usize::try_from(raw_len).map_err(|_| {
        crate::member::NodeError::Storage(format!("{table} exceeds maximum persisted {unit}: {raw_len} > {max_rows}"))
    })?;
    if len > max_rows {
        return Err(crate::member::NodeError::Storage(format!(
            "{table} exceeds maximum persisted {unit}: {len} > {max_rows}"
        )));
    }
    Ok(len)
}
