//! Read and BLAKE3-verified recovery for [`super::namespaced::GroupNamespaceStore`].
// r[impl molten.consensus.dynamic_membership_and_multiraft]

use std::collections::BTreeMap;

use molten_raft_core::model::ReplicaSnapshot;
use molten_raft_core::model::ReplicatedEntry;
use molten_raft_core::reconfig::ConfigLogEntry;
use molten_raft_core::reconfig::SnapshotConfigBoundary;
use redb::ReadableDatabase;
use redb::ReadableTable;
use redb::TableDefinition;

use super::GroupNamespaceStore;
use super::KEY_SNAPSHOT_CONFIG;
use super::LoadedGroupState;
use super::codec::StoredConfigLogEntry;
use super::codec::StoredSnapshotConfigBoundary;
use crate::identity::content_ref_bytes;
use crate::node::RuntimeError;
use crate::store::KEY_HARD_STATE;
use crate::store::KEY_SNAPSHOT_BYTES;
use crate::store::KEY_SNAPSHOT_META;
use crate::store::PersistedHardState;
use crate::store::model::StoredEntry;
use crate::store::model::StoredSnapshot;

impl GroupNamespaceStore {
    /// Load and BLAKE3-verify all persisted state for this single group namespace.
    pub fn load_group_state(&self) -> Result<LoadedGroupState, RuntimeError> {
        let db = self.lock_db()?;
        let read = db.begin_read().map_err(|err| RuntimeError::Storage(format!("begin group read: {err}")))?;
        let meta = read
            .open_table(TableDefinition::<&str, &[u8]>::new(&self.meta_table))
            .map_err(|err| RuntimeError::Storage(format!("open group meta: {err}")))?;
        let hard_state = meta
            .get(KEY_HARD_STATE)
            .map_err(|err| RuntimeError::Storage(format!("read hard_state: {err}")))?
            .map(|guard| {
                serde_json::from_slice::<PersistedHardState>(guard.value())
                    .map_err(|err| RuntimeError::Storage(format!("decode hard_state: {err}")))
            })
            .transpose()?;
        let snapshot = match (
            meta.get(KEY_SNAPSHOT_META).map_err(|err| RuntimeError::Storage(format!("read snap meta: {err}")))?,
            meta.get(KEY_SNAPSHOT_BYTES)
                .map_err(|err| RuntimeError::Storage(format!("read snap bytes: {err}")))?,
        ) {
            (Some(m), Some(b)) => {
                let stored: StoredSnapshot = serde_json::from_slice(m.value())
                    .map_err(|err| RuntimeError::Storage(format!("decode snap meta: {err}")))?;
                let bytes = b.value().to_vec();
                if content_ref_bytes(&bytes) != stored.application_state_ref {
                    return Err(RuntimeError::Storage("corrupted group snapshot bytes".to_owned()));
                }
                Some((ReplicaSnapshot::from(stored), bytes))
            }
            (None, None) => None,
            _ => return Err(RuntimeError::Storage("inconsistent group snapshot metadata/bytes".to_owned())),
        };
        let snapshot_config = meta
            .get(KEY_SNAPSHOT_CONFIG)
            .map_err(|err| RuntimeError::Storage(format!("read snapshot config: {err}")))?
            .map(|guard| {
                serde_json::from_slice::<StoredSnapshotConfigBoundary>(guard.value())
                    .map(SnapshotConfigBoundary::from)
                    .map_err(|err| RuntimeError::Storage(format!("decode snapshot config: {err}")))
            })
            .transpose()?;

        let log_table = read
            .open_table(TableDefinition::<u64, &[u8]>::new(&self.log_table))
            .map_err(|err| RuntimeError::Storage(format!("open group log: {err}")))?;
        let mut log = Vec::new();
        for row in log_table.iter().map_err(|err| RuntimeError::Storage(format!("iter group log: {err}")))? {
            let (_, val) = row.map_err(|err| RuntimeError::Storage(format!("read log row: {err}")))?;
            let stored: StoredEntry = serde_json::from_slice(val.value())
                .map_err(|err| RuntimeError::Storage(format!("decode log entry: {err}")))?;
            log.push(ReplicatedEntry::from(stored));
        }

        let payload_table = read
            .open_table(TableDefinition::<&str, &[u8]>::new(&self.payload_table))
            .map_err(|err| RuntimeError::Storage(format!("open group payloads: {err}")))?;
        let mut payloads = BTreeMap::new();
        for row in payload_table.iter().map_err(|err| RuntimeError::Storage(format!("iter payloads: {err}")))? {
            let (k, v) = row.map_err(|err| RuntimeError::Storage(format!("read payload row: {err}")))?;
            let cmd_ref = k.value().to_owned();
            let bytes = v.value().to_vec();
            if content_ref_bytes(&bytes) != cmd_ref {
                return Err(RuntimeError::Storage(format!("corrupted group payload for {cmd_ref}")));
            }
            payloads.insert(cmd_ref, bytes);
        }

        let config_table = read
            .open_table(TableDefinition::<u64, &[u8]>::new(&self.config_table))
            .map_err(|err| RuntimeError::Storage(format!("open group configs: {err}")))?;
        let mut config_entries = Vec::new();
        for row in config_table.iter().map_err(|err| RuntimeError::Storage(format!("iter configs: {err}")))? {
            let (_, val) = row.map_err(|err| RuntimeError::Storage(format!("read config row: {err}")))?;
            let stored: StoredConfigLogEntry = serde_json::from_slice(val.value())
                .map_err(|err| RuntimeError::Storage(format!("decode config entry: {err}")))?;
            config_entries.push(ConfigLogEntry::from(stored));
        }

        Ok(LoadedGroupState {
            routing_key: self.routing_key,
            hard_state,
            log,
            payloads,
            snapshot,
            snapshot_config,
            config_entries,
        })
    }
}
