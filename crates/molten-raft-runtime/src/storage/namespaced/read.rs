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
    pub fn load_group_state(&self) -> Result<super::LoadedGroupState, crate::member::RuntimeError> {
        let db = self.lock_db()?;
        let read = db
            .begin_read()
            .map_err(|err| crate::member::RuntimeError::Storage(format!("begin group read: {err}")))?;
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

    fn load_meta_state(&self, read: &redb::ReadTransaction) -> Result<LoadedMetaState, crate::member::RuntimeError> {
        let meta = read
            .open_table(redb::TableDefinition::<&str, &[u8]>::new(&self.meta_table))
            .map_err(|err| crate::member::RuntimeError::Storage(format!("open group meta: {err}")))?;
        let hard_state = meta
            .get(crate::storage::KEY_HARD_STATE)
            .map_err(|err| crate::member::RuntimeError::Storage(format!("read hard_state: {err}")))?
            .map(|guard| {
                serde_json::from_slice::<crate::storage::PersistedHardState>(guard.value())
                    .map_err(|err| crate::member::RuntimeError::Storage(format!("decode hard_state: {err}")))
            })
            .transpose()?;
        let snapshot = match (
            meta.get(crate::storage::KEY_SNAPSHOT_META)
                .map_err(|err| crate::member::RuntimeError::Storage(format!("read snap meta: {err}")))?,
            meta.get(crate::storage::KEY_SNAPSHOT_BYTES)
                .map_err(|err| crate::member::RuntimeError::Storage(format!("read snap bytes: {err}")))?,
        ) {
            (Some(m), Some(b)) => {
                let stored: crate::storage::model::StoredSnapshot = serde_json::from_slice(m.value())
                    .map_err(|err| crate::member::RuntimeError::Storage(format!("decode snap meta: {err}")))?;
                let bytes = b.value().to_vec();
                if crate::naming::content_ref_bytes(&bytes) != stored.application_state_ref {
                    return Err(crate::member::RuntimeError::Storage("corrupted group snapshot bytes".to_owned()));
                }
                Some((molten_raft_core::model::ReplicaSnapshot::from(stored), bytes))
            }
            (None, None) => None,
            _ => {
                return Err(crate::member::RuntimeError::Storage(
                    "inconsistent group snapshot metadata/bytes".to_owned(),
                ));
            }
        };
        let snapshot_config = meta
            .get(super::KEY_SNAPSHOT_CONFIG)
            .map_err(|err| crate::member::RuntimeError::Storage(format!("read snapshot config: {err}")))?
            .map(|guard| {
                serde_json::from_slice::<super::codec::StoredSnapshotConfigBoundary>(guard.value())
                    .map(molten_raft_core::reconfig::SnapshotConfigBoundary::from)
                    .map_err(|err| crate::member::RuntimeError::Storage(format!("decode snapshot config: {err}")))
            })
            .transpose()?;
        Ok((hard_state, snapshot, snapshot_config))
    }

    fn load_log_entries(
        &self,
        read: &redb::ReadTransaction,
    ) -> Result<Vec<molten_raft_core::model::ReplicatedEntry>, crate::member::RuntimeError> {
        let log_table = read
            .open_table(redb::TableDefinition::<u64, &[u8]>::new(&self.log_table))
            .map_err(|err| crate::member::RuntimeError::Storage(format!("open group log: {err}")))?;
        let raw_log_len = log_table
            .len()
            .map_err(|err| crate::member::RuntimeError::Storage(format!("len group log: {err}")))?;
        let log_len = bounded_table_len(raw_log_len, MAX_PERSISTED_GROUP_LOG_ENTRIES, "group log table", "entries")?;
        let mut log = Vec::with_capacity(log_len);
        for row in log_table
            .iter()
            .map_err(|err| crate::member::RuntimeError::Storage(format!("iter group log: {err}")))?
        {
            if log.len() >= MAX_PERSISTED_GROUP_LOG_ENTRIES {
                return Err(crate::member::RuntimeError::Storage(format!(
                    "group log table exceeded maximum persisted entries ({MAX_PERSISTED_GROUP_LOG_ENTRIES})"
                )));
            }
            let (_, val) = row.map_err(|err| crate::member::RuntimeError::Storage(format!("read log row: {err}")))?;
            let stored: crate::storage::model::StoredEntry = serde_json::from_slice(val.value())
                .map_err(|err| crate::member::RuntimeError::Storage(format!("decode log entry: {err}")))?;
            log.push(molten_raft_core::model::ReplicatedEntry::from(stored));
        }
        Ok(log)
    }

    fn load_payloads(
        &self,
        read: &redb::ReadTransaction,
    ) -> Result<std::collections::BTreeMap<String, Vec<u8>>, crate::member::RuntimeError> {
        let payload_table = read
            .open_table(redb::TableDefinition::<&str, &[u8]>::new(&self.payload_table))
            .map_err(|err| crate::member::RuntimeError::Storage(format!("open group payloads: {err}")))?;
        let raw_payload_len = payload_table
            .len()
            .map_err(|err| crate::member::RuntimeError::Storage(format!("len group payloads: {err}")))?;
        let _payload_len =
            bounded_table_len(raw_payload_len, MAX_PERSISTED_GROUP_PAYLOADS, "group payload table", "payloads")?;
        payload_table
            .iter()
            .map_err(|err| crate::member::RuntimeError::Storage(format!("iter payloads: {err}")))?
            .enumerate()
            .map(|(idx, row)| {
                if idx >= MAX_PERSISTED_GROUP_PAYLOADS {
                    return Err(crate::member::RuntimeError::Storage(format!(
                        "group payload table exceeded maximum persisted payloads ({MAX_PERSISTED_GROUP_PAYLOADS})"
                    )));
                }
                let (k, v) =
                    row.map_err(|err| crate::member::RuntimeError::Storage(format!("read payload row: {err}")))?;
                let cmd_ref = k.value().to_owned();
                let bytes = v.value().to_vec();
                if crate::naming::content_ref_bytes(&bytes) != cmd_ref {
                    return Err(crate::member::RuntimeError::Storage(format!("corrupted group payload for {cmd_ref}")));
                }
                Ok((cmd_ref, bytes))
            })
            .collect()
    }

    fn load_config_entries(
        &self,
        read: &redb::ReadTransaction,
    ) -> Result<Vec<molten_raft_core::reconfig::ConfigLogEntry>, crate::member::RuntimeError> {
        let config_table = read
            .open_table(redb::TableDefinition::<u64, &[u8]>::new(&self.config_table))
            .map_err(|err| crate::member::RuntimeError::Storage(format!("open group configs: {err}")))?;
        let raw_config_len = config_table
            .len()
            .map_err(|err| crate::member::RuntimeError::Storage(format!("len group configs: {err}")))?;
        let config_len =
            bounded_table_len(raw_config_len, MAX_PERSISTED_GROUP_CONFIG_ENTRIES, "group config table", "entries")?;
        let mut config_entries = Vec::with_capacity(config_len);
        for row in config_table
            .iter()
            .map_err(|err| crate::member::RuntimeError::Storage(format!("iter configs: {err}")))?
        {
            if config_entries.len() >= MAX_PERSISTED_GROUP_CONFIG_ENTRIES {
                return Err(crate::member::RuntimeError::Storage(format!(
                    "group config table exceeded maximum persisted entries ({MAX_PERSISTED_GROUP_CONFIG_ENTRIES})"
                )));
            }
            let (_, val) =
                row.map_err(|err| crate::member::RuntimeError::Storage(format!("read config row: {err}")))?;
            let stored: super::codec::StoredConfigLogEntry = serde_json::from_slice(val.value())
                .map_err(|err| crate::member::RuntimeError::Storage(format!("decode config entry: {err}")))?;
            config_entries.push(molten_raft_core::reconfig::ConfigLogEntry::from(stored));
        }
        Ok(config_entries)
    }
}

fn bounded_table_len(
    raw_len: u64,
    limit: usize,
    table_label: &str,
    unit_label: &str,
) -> Result<usize, crate::member::RuntimeError> {
    let len = usize::try_from(raw_len).map_err(|_| {
        crate::member::RuntimeError::Storage(format!(
            "{table_label} exceeds maximum persisted {unit_label}: {raw_len} > {limit}"
        ))
    })?;
    if len > limit {
        return Err(crate::member::RuntimeError::Storage(format!(
            "{table_label} exceeds maximum persisted {unit_label}: {len} > {limit}"
        )));
    }
    Ok(len)
}
