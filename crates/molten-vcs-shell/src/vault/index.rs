//! State-machine command application and direct Redb secondary index reads.

use redb::ReadableDatabase;

impl super::cas::AspenRepositoryStore {
    /// Applies one [`molten_vcs_core::RepositoryCommand`] using the next monotonic local log index
    /// and persists atomically.
    pub fn apply_command(
        &mut self,
        cmd: molten_vcs_core::RepositoryCommand,
    ) -> Result<molten_vcs_core::ApplyReceipt, super::fault::RepositoryStoreError> {
        let next_index = self.state.last_applied_index.checked_add(1).ok_or_else(|| {
            molten_vcs_core::StateError::ArithmeticOverflow {
                field: "last_applied_index".to_string(),
            }
        })?;
        let term = self.state.last_applied_term.max(1);
        self.apply_replicated(
            molten_vcs_core::LogPosition {
                log_index: next_index,
                term,
            },
            cmd,
        )
    }

    /// Applies one Raft-replicated `(pos, cmd)` and atomically persists snapshot + indices.
    pub fn apply_replicated(
        &mut self,
        pos: molten_vcs_core::LogPosition,
        cmd: molten_vcs_core::RepositoryCommand,
    ) -> Result<molten_vcs_core::ApplyReceipt, super::fault::RepositoryStoreError> {
        let mut next_state = self.state.clone();
        let receipt = next_state.apply_committed(pos, cmd)?;
        super::schema::persist_state_and_indices(&self.db, &next_state)?;
        self.state = next_state;
        Ok(receipt)
    }

    /// Reads an indexed [`molten_vcs_core::RefRecord`] directly from Redb.
    pub fn read_indexed_ref(
        &self,
        target: molten_vcs_core::RefKey<'_>,
    ) -> Result<Option<molten_vcs_core::RefRecord>, super::fault::RepositoryStoreError> {
        let key = format!("{}\0{}", target.repo, target.ref_name);
        let tx = self.db.begin_read().map_err(|err| super::fault::RepositoryStoreError::Database {
            context: "begin_read read_indexed_ref".to_string(),
            message: err.to_string(),
        })?;
        let table = tx.open_table(super::schema::REF_INDEX_TABLE).map_err(|err| {
            super::fault::RepositoryStoreError::Database {
                context: "open REF_INDEX_TABLE".to_string(),
                message: err.to_string(),
            }
        })?;
        debug_assert!(!key.is_empty());
        debug_assert!(key.contains('\0'));
        match table.get(key.as_str()).map_err(|err| super::fault::RepositoryStoreError::Database {
            context: "get REF_INDEX_TABLE".to_string(),
            message: err.to_string(),
        })? {
            Some(guard) => {
                let rec: molten_vcs_core::RefRecord = serde_json::from_slice(guard.value()).map_err(|err| {
                    super::fault::RepositoryStoreError::InvalidData {
                        context: "decode RefRecord".to_string(),
                        message: err.to_string(),
                    }
                })?;
                Ok(Some(rec))
            }
            None => Ok(None),
        }
    }

    /// Reads an indexed [`molten_vcs_core::JjOperation`] directly from Redb.
    pub fn read_indexed_jj_op(
        &self,
        repo: &str,
        op_id: &molten_vcs_core::ContentDigest,
    ) -> Result<Option<molten_vcs_core::JjOperation>, super::fault::RepositoryStoreError> {
        let key = format!("{repo}\0{}", op_id.as_str());
        let tx = self.db.begin_read().map_err(|err| super::fault::RepositoryStoreError::Database {
            context: "begin_read read_indexed_jj_op".to_string(),
            message: err.to_string(),
        })?;
        let table =
            tx.open_table(super::schema::JJ_OP_TABLE)
                .map_err(|err| super::fault::RepositoryStoreError::Database {
                    context: "open JJ_OP_TABLE".to_string(),
                    message: err.to_string(),
                })?;
        debug_assert!(!key.is_empty());
        debug_assert!(key.contains('\0'));
        match table.get(key.as_str()).map_err(|err| super::fault::RepositoryStoreError::Database {
            context: "get JJ_OP_TABLE".to_string(),
            message: err.to_string(),
        })? {
            Some(guard) => {
                let op: molten_vcs_core::JjOperation = serde_json::from_slice(guard.value()).map_err(|err| {
                    super::fault::RepositoryStoreError::InvalidData {
                        context: "decode JjOperation".to_string(),
                        message: err.to_string(),
                    }
                })?;
                Ok(Some(op))
            }
            None => Ok(None),
        }
    }

    /// Reads an indexed [`molten_vcs_core::CobRecord`] directly from Redb.
    pub fn read_indexed_cob(
        &self,
        target: molten_vcs_core::CobKey<'_>,
    ) -> Result<Option<molten_vcs_core::CobRecord>, super::fault::RepositoryStoreError> {
        let key = format!("{}\0{}\0{}", target.repo, target.cob_type, target.object_id);
        let tx = self.db.begin_read().map_err(|err| super::fault::RepositoryStoreError::Database {
            context: "begin_read read_indexed_cob".to_string(),
            message: err.to_string(),
        })?;
        let table = tx.open_table(super::schema::COB_INDEX_TABLE).map_err(|err| {
            super::fault::RepositoryStoreError::Database {
                context: "open COB_INDEX_TABLE".to_string(),
                message: err.to_string(),
            }
        })?;
        debug_assert!(!key.is_empty());
        debug_assert!(key.contains('\0'));
        match table.get(key.as_str()).map_err(|err| super::fault::RepositoryStoreError::Database {
            context: "get COB_INDEX_TABLE".to_string(),
            message: err.to_string(),
        })? {
            Some(guard) => {
                let cob: molten_vcs_core::CobRecord = serde_json::from_slice(guard.value()).map_err(|err| {
                    super::fault::RepositoryStoreError::InvalidData {
                        context: "decode CobRecord".to_string(),
                        message: err.to_string(),
                    }
                })?;
                Ok(Some(cob))
            }
            None => Ok(None),
        }
    }
}
