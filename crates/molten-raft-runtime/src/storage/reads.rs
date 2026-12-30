//! Read and recovery operations for [`super::RedbRaftStore`].

use redb::ReadableDatabase;
use redb::ReadableTable;
use redb::ReadableTableMetadata;

const MAX_PERSISTED_LOG_ENTRIES: usize = 65_536;
const MAX_PERSISTED_PAYLOADS: usize = 65_536;

impl super::RedbRaftStore {
    /// Load all persisted hard state, log entries, command payloads, and snapshot.
    pub fn load(&self) -> Result<super::LoadedStoreState, crate::member::RuntimeError> {
        let db = self.lock_db()?;
        let read = db
            .begin_read()
            .map_err(|error| crate::member::RuntimeError::Storage(format!("begin read txn: {error}")))?;
        let meta = read
            .open_table(super::META_TABLE)
            .map_err(|error| crate::member::RuntimeError::Storage(format!("open meta table: {error}")))?;
        let hard_state = match meta
            .get(super::KEY_HARD_STATE)
            .map_err(|error| crate::member::RuntimeError::Storage(format!("read hard_state: {error}")))?
        {
            Some(guard) => Some(
                serde_json::from_slice::<super::PersistedHardState>(guard.value())
                    .map_err(|error| crate::member::RuntimeError::Storage(format!("decode hard_state: {error}")))?,
            ),
            None => None,
        };
        let snapshot = match (
            meta.get(super::KEY_SNAPSHOT_META)
                .map_err(|error| crate::member::RuntimeError::Storage(format!("read snapshot_meta: {error}")))?,
            meta.get(super::KEY_SNAPSHOT_BYTES)
                .map_err(|error| crate::member::RuntimeError::Storage(format!("read snapshot_bytes: {error}")))?,
        ) {
            (Some(meta_guard), Some(bytes_guard)) => {
                let stored: super::model::StoredSnapshot = serde_json::from_slice(meta_guard.value())
                    .map_err(|error| crate::member::RuntimeError::Storage(format!("decode snapshot_meta: {error}")))?;
                let bytes = bytes_guard.value().to_vec();
                if crate::naming::content_ref_bytes(&bytes) != stored.application_state_ref {
                    return Err(crate::member::RuntimeError::Storage(
                        "persisted snapshot bytes do not match application_state_ref".to_owned(),
                    ));
                }
                Some((molten_raft_core::model::ReplicaSnapshot::from(stored), bytes))
            }
            (None, None) => None,
            _ => {
                return Err(crate::member::RuntimeError::Storage(
                    "inconsistent snapshot metadata/bytes in Redb".to_owned(),
                ));
            }
        };
        let genesis_seed = match (
            meta.get(super::KEY_GENESIS_SEED_META)
                .map_err(|error| crate::member::RuntimeError::Storage(format!("read genesis_seed_meta: {error}")))?,
            meta.get(super::KEY_GENESIS_SEED_BYTES)
                .map_err(|error| crate::member::RuntimeError::Storage(format!("read genesis_seed_bytes: {error}")))?,
        ) {
            (Some(meta_guard), Some(bytes_guard)) => {
                let stored: super::model::StoredGenesisSeedMeta =
                    serde_json::from_slice(meta_guard.value()).map_err(|error| {
                        crate::member::RuntimeError::Storage(format!("decode genesis_seed_meta: {error}"))
                    })?;
                let bytes = bytes_guard.value().to_vec();
                if crate::naming::content_ref_bytes(&bytes) != stored.application_state_ref {
                    return Err(crate::member::RuntimeError::Storage(
                        "persisted genesis seed bytes do not match application_state_ref".to_owned(),
                    ));
                }
                Some(crate::protocol::GenesisSeedPayload {
                    snapshot_index: stored.snapshot_index,
                    snapshot_term: stored.snapshot_term,
                    application_state_ref: stored.application_state_ref,
                    bytes,
                })
            }
            (None, None) => None,
            _ => {
                return Err(crate::member::RuntimeError::Storage(
                    "inconsistent genesis seed metadata/bytes in Redb".to_owned(),
                ));
            }
        };

        let log_table = read
            .open_table(super::LOG_TABLE)
            .map_err(|error| crate::member::RuntimeError::Storage(format!("open log table: {error}")))?;
        let raw_log_len = log_table
            .len()
            .map_err(|error| crate::member::RuntimeError::Storage(format!("len log table: {error}")))?;
        let log_len = usize::try_from(raw_log_len).map_err(|_| {
            crate::member::RuntimeError::Storage(format!(
                "log table exceeds maximum persisted entries: {raw_log_len} > {MAX_PERSISTED_LOG_ENTRIES}"
            ))
        })?;
        if log_len > MAX_PERSISTED_LOG_ENTRIES {
            return Err(crate::member::RuntimeError::Storage(format!(
                "log table exceeds maximum persisted entries: {log_len} > {MAX_PERSISTED_LOG_ENTRIES}"
            )));
        }
        let mut log = Vec::with_capacity(log_len);
        for row in log_table
            .iter()
            .map_err(|error| crate::member::RuntimeError::Storage(format!("iter log table: {error}")))?
        {
            if log.len() >= MAX_PERSISTED_LOG_ENTRIES {
                return Err(crate::member::RuntimeError::Storage(format!(
                    "log table exceeded maximum persisted entries ({MAX_PERSISTED_LOG_ENTRIES})"
                )));
            }
            let (_index, value) =
                row.map_err(|error| crate::member::RuntimeError::Storage(format!("read log row: {error}")))?;
            let stored: super::model::StoredEntry = serde_json::from_slice(value.value())
                .map_err(|error| crate::member::RuntimeError::Storage(format!("decode log entry: {error}")))?;
            log.push(molten_raft_core::model::ReplicatedEntry::from(stored));
        }

        let payload_table = read
            .open_table(super::PAYLOAD_TABLE)
            .map_err(|error| crate::member::RuntimeError::Storage(format!("open payload table: {error}")))?;
        let raw_payload_len = payload_table
            .len()
            .map_err(|error| crate::member::RuntimeError::Storage(format!("len payload table: {error}")))?;
        let payload_len = usize::try_from(raw_payload_len).map_err(|_| {
            crate::member::RuntimeError::Storage(format!(
                "payload table exceeds maximum persisted payloads: {raw_payload_len} > {MAX_PERSISTED_PAYLOADS}"
            ))
        })?;
        if payload_len > MAX_PERSISTED_PAYLOADS {
            return Err(crate::member::RuntimeError::Storage(format!(
                "payload table exceeds maximum persisted payloads: {payload_len} > {MAX_PERSISTED_PAYLOADS}"
            )));
        }
        let payloads = payload_table
            .iter()
            .map_err(|error| crate::member::RuntimeError::Storage(format!("iter payload table: {error}")))?
            .enumerate()
            .map(|(idx, row)| {
                if idx >= MAX_PERSISTED_PAYLOADS {
                    return Err(crate::member::RuntimeError::Storage(format!(
                        "payload table exceeded maximum persisted payloads ({MAX_PERSISTED_PAYLOADS})"
                    )));
                }
                let (key, value) =
                    row.map_err(|error| crate::member::RuntimeError::Storage(format!("read payload row: {error}")))?;
                let command_ref = key.value().to_owned();
                let bytes = value.value().to_vec();
                if crate::naming::content_ref_bytes(&bytes) != command_ref {
                    return Err(crate::member::RuntimeError::Storage(format!(
                        "corrupted command payload for {command_ref}"
                    )));
                }
                Ok((command_ref, bytes))
            })
            .collect::<Result<std::collections::BTreeMap<_, _>, crate::member::RuntimeError>>()?;

        Ok(super::LoadedStoreState {
            hard_state,
            log,
            payloads,
            snapshot,
            genesis_seed,
        })
    }

    /// Load hard state, log entries, command payloads, and snapshot/seed metadata
    /// without eagerly copying large snapshot/genesis blobs into memory.
    pub fn load_metadata(&self) -> Result<super::LoadedStoreMetadata, crate::member::RuntimeError> {
        let db = self.lock_db()?;
        let read = db
            .begin_read()
            .map_err(|error| crate::member::RuntimeError::Storage(format!("begin read txn: {error}")))?;
        let meta = read
            .open_table(super::META_TABLE)
            .map_err(|error| crate::member::RuntimeError::Storage(format!("open meta table: {error}")))?;
        let hard_state = match meta
            .get(super::KEY_HARD_STATE)
            .map_err(|error| crate::member::RuntimeError::Storage(format!("read hard_state: {error}")))?
        {
            Some(guard) => Some(
                serde_json::from_slice::<super::PersistedHardState>(guard.value())
                    .map_err(|error| crate::member::RuntimeError::Storage(format!("decode hard_state: {error}")))?,
            ),
            None => None,
        };
        let snapshot = match (
            meta.get(super::KEY_SNAPSHOT_META)
                .map_err(|error| crate::member::RuntimeError::Storage(format!("read snapshot_meta: {error}")))?,
            meta.get(super::KEY_SNAPSHOT_BYTES)
                .map_err(|error| crate::member::RuntimeError::Storage(format!("read snapshot_bytes: {error}")))?
                .is_some(),
        ) {
            (Some(meta_guard), true) => {
                let stored: super::model::StoredSnapshot = serde_json::from_slice(meta_guard.value())
                    .map_err(|error| crate::member::RuntimeError::Storage(format!("decode snapshot_meta: {error}")))?;
                Some(molten_raft_core::model::ReplicaSnapshot::from(stored))
            }
            (None, false) => None,
            _ => {
                return Err(crate::member::RuntimeError::Storage(
                    "inconsistent snapshot metadata/bytes in Redb".to_owned(),
                ));
            }
        };
        let has_genesis_seed = match (
            meta.get(super::KEY_GENESIS_SEED_META)
                .map_err(|error| crate::member::RuntimeError::Storage(format!("read genesis_seed_meta: {error}")))?
                .is_some(),
            meta.get(super::KEY_GENESIS_SEED_BYTES)
                .map_err(|error| crate::member::RuntimeError::Storage(format!("read genesis_seed_bytes: {error}")))?
                .is_some(),
        ) {
            (true, true) => true,
            (false, false) => false,
            _ => {
                return Err(crate::member::RuntimeError::Storage(
                    "inconsistent genesis seed metadata/bytes in Redb".to_owned(),
                ));
            }
        };

        let log_table = read
            .open_table(super::LOG_TABLE)
            .map_err(|error| crate::member::RuntimeError::Storage(format!("open log table: {error}")))?;
        let raw_log_len = log_table
            .len()
            .map_err(|error| crate::member::RuntimeError::Storage(format!("len log table: {error}")))?;
        let log_len = usize::try_from(raw_log_len).map_err(|_| {
            crate::member::RuntimeError::Storage(format!(
                "log table exceeds maximum persisted entries: {raw_log_len} > {MAX_PERSISTED_LOG_ENTRIES}"
            ))
        })?;
        if log_len > MAX_PERSISTED_LOG_ENTRIES {
            return Err(crate::member::RuntimeError::Storage(format!(
                "log table exceeds maximum persisted entries: {log_len} > {MAX_PERSISTED_LOG_ENTRIES}"
            )));
        }
        let mut log = Vec::with_capacity(log_len);
        for row in log_table
            .iter()
            .map_err(|error| crate::member::RuntimeError::Storage(format!("iter log table: {error}")))?
        {
            if log.len() >= MAX_PERSISTED_LOG_ENTRIES {
                return Err(crate::member::RuntimeError::Storage(format!(
                    "log table exceeded maximum persisted entries ({MAX_PERSISTED_LOG_ENTRIES})"
                )));
            }
            let (_index, value) =
                row.map_err(|error| crate::member::RuntimeError::Storage(format!("read log row: {error}")))?;
            let stored: super::model::StoredEntry = serde_json::from_slice(value.value())
                .map_err(|error| crate::member::RuntimeError::Storage(format!("decode log entry: {error}")))?;
            log.push(molten_raft_core::model::ReplicatedEntry::from(stored));
        }

        let payload_table = read
            .open_table(super::PAYLOAD_TABLE)
            .map_err(|error| crate::member::RuntimeError::Storage(format!("open payload table: {error}")))?;
        let raw_payload_len = payload_table
            .len()
            .map_err(|error| crate::member::RuntimeError::Storage(format!("len payload table: {error}")))?;
        let payload_len = usize::try_from(raw_payload_len).map_err(|_| {
            crate::member::RuntimeError::Storage(format!(
                "payload table exceeds maximum persisted payloads: {raw_payload_len} > {MAX_PERSISTED_PAYLOADS}"
            ))
        })?;
        if payload_len > MAX_PERSISTED_PAYLOADS {
            return Err(crate::member::RuntimeError::Storage(format!(
                "payload table exceeds maximum persisted payloads: {payload_len} > {MAX_PERSISTED_PAYLOADS}"
            )));
        }
        let payloads = payload_table
            .iter()
            .map_err(|error| crate::member::RuntimeError::Storage(format!("iter payload table: {error}")))?
            .enumerate()
            .map(|(idx, row)| {
                if idx >= MAX_PERSISTED_PAYLOADS {
                    return Err(crate::member::RuntimeError::Storage(format!(
                        "payload table exceeded maximum persisted payloads ({MAX_PERSISTED_PAYLOADS})"
                    )));
                }
                let (key, value) =
                    row.map_err(|error| crate::member::RuntimeError::Storage(format!("read payload row: {error}")))?;
                let command_ref = key.value().to_owned();
                let bytes = value.value().to_vec();
                if crate::naming::content_ref_bytes(&bytes) != command_ref {
                    return Err(crate::member::RuntimeError::Storage(format!(
                        "corrupted command payload for {command_ref}"
                    )));
                }
                Ok((command_ref, bytes))
            })
            .collect::<Result<std::collections::BTreeMap<_, _>, crate::member::RuntimeError>>()?;

        Ok(super::LoadedStoreMetadata {
            hard_state,
            log,
            payloads,
            snapshot,
            has_genesis_seed,
        })
    }

    /// Load and BLAKE3-verify the persisted snapshot bytes on demand.
    pub fn load_snapshot_bytes(&self) -> Result<Option<Vec<u8>>, crate::member::RuntimeError> {
        let db = self.lock_db()?;
        let read = db
            .begin_read()
            .map_err(|error| crate::member::RuntimeError::Storage(format!("begin read txn: {error}")))?;
        let meta = read
            .open_table(super::META_TABLE)
            .map_err(|error| crate::member::RuntimeError::Storage(format!("open meta table: {error}")))?;
        match (
            meta.get(super::KEY_SNAPSHOT_META)
                .map_err(|error| crate::member::RuntimeError::Storage(format!("read snapshot_meta: {error}")))?,
            meta.get(super::KEY_SNAPSHOT_BYTES)
                .map_err(|error| crate::member::RuntimeError::Storage(format!("read snapshot_bytes: {error}")))?,
        ) {
            (Some(meta_guard), Some(bytes_guard)) => {
                let stored: super::model::StoredSnapshot = serde_json::from_slice(meta_guard.value())
                    .map_err(|error| crate::member::RuntimeError::Storage(format!("decode snapshot_meta: {error}")))?;
                let bytes = bytes_guard.value().to_vec();
                if crate::naming::content_ref_bytes(&bytes) != stored.application_state_ref {
                    return Err(crate::member::RuntimeError::Storage(
                        "persisted snapshot bytes do not match application_state_ref".to_owned(),
                    ));
                }
                Ok(Some(bytes))
            }
            (None, None) => Ok(None),
            _ => Err(crate::member::RuntimeError::Storage("inconsistent snapshot metadata/bytes in Redb".to_owned())),
        }
    }

    /// Load and BLAKE3-verify the persisted genesis seed snapshot on demand.
    pub fn load_genesis_seed(
        &self,
    ) -> Result<Option<crate::protocol::GenesisSeedPayload>, crate::member::RuntimeError> {
        let db = self.lock_db()?;
        let read = db
            .begin_read()
            .map_err(|error| crate::member::RuntimeError::Storage(format!("begin read txn: {error}")))?;
        let meta = read
            .open_table(super::META_TABLE)
            .map_err(|error| crate::member::RuntimeError::Storage(format!("open meta table: {error}")))?;
        match (
            meta.get(super::KEY_GENESIS_SEED_META)
                .map_err(|error| crate::member::RuntimeError::Storage(format!("read genesis_seed_meta: {error}")))?,
            meta.get(super::KEY_GENESIS_SEED_BYTES)
                .map_err(|error| crate::member::RuntimeError::Storage(format!("read genesis_seed_bytes: {error}")))?,
        ) {
            (Some(meta_guard), Some(bytes_guard)) => {
                let stored: super::model::StoredGenesisSeedMeta =
                    serde_json::from_slice(meta_guard.value()).map_err(|error| {
                        crate::member::RuntimeError::Storage(format!("decode genesis_seed_meta: {error}"))
                    })?;
                let bytes = bytes_guard.value().to_vec();
                if crate::naming::content_ref_bytes(&bytes) != stored.application_state_ref {
                    return Err(crate::member::RuntimeError::Storage(
                        "persisted genesis seed bytes do not match application_state_ref".to_owned(),
                    ));
                }
                Ok(Some(crate::protocol::GenesisSeedPayload {
                    snapshot_index: stored.snapshot_index,
                    snapshot_term: stored.snapshot_term,
                    application_state_ref: stored.application_state_ref,
                    bytes,
                }))
            }
            (None, None) => Ok(None),
            _ => {
                Err(crate::member::RuntimeError::Storage("inconsistent genesis seed metadata/bytes in Redb".to_owned()))
            }
        }
    }
}
