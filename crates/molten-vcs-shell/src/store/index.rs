//! State-machine command application and direct Redb secondary index reads.

use molten_vcs_core::CobRecord;
use molten_vcs_core::JjOperation;
use molten_vcs_core::RefRecord;
use molten_vcs_core::VcsApplyReceipt;
use molten_vcs_core::VcsCommand;
use molten_vcs_core::VcsDigest;
use molten_vcs_core::VcsStateError;
use redb::ReadableDatabase;

use super::cas::AspenVcsStore;
use super::error::VcsStoreError;
use super::schema::COB_INDEX_TABLE;
use super::schema::JJ_OP_TABLE;
use super::schema::REF_INDEX_TABLE;
use super::schema::persist_state_and_indices;

impl AspenVcsStore {
    /// Applies one [`VcsCommand`] using the next monotonic local log index and persists atomically.
    pub fn apply_command(&mut self, cmd: VcsCommand) -> Result<VcsApplyReceipt, VcsStoreError> {
        let next_index =
            self.state.last_applied_index.checked_add(1).ok_or_else(|| VcsStateError::ArithmeticOverflow {
                field: "last_applied_index".to_string(),
            })?;
        let term = self.state.last_applied_term.max(1);
        self.apply_replicated(next_index, term, cmd)
    }

    /// Applies one Raft-replicated `(log_index, term, cmd)` and atomically persists snapshot +
    /// indices.
    pub fn apply_replicated(
        &mut self,
        log_index: u64,
        term: u64,
        cmd: VcsCommand,
    ) -> Result<VcsApplyReceipt, VcsStoreError> {
        let mut next_state = self.state.clone();
        let receipt = next_state.apply_committed(log_index, term, cmd)?;
        persist_state_and_indices(&self.db, &next_state)?;
        self.state = next_state;
        Ok(receipt)
    }

    /// Reads an indexed [`RefRecord`] directly from Redb.
    pub fn read_indexed_ref(&self, repo: &str, ref_name: &str) -> Result<Option<RefRecord>, VcsStoreError> {
        let key = format!("{repo}\0{ref_name}");
        let tx = self.db.begin_read().map_err(|err| VcsStoreError::Database {
            context: "begin_read read_indexed_ref".to_string(),
            message: err.to_string(),
        })?;
        let table = tx.open_table(REF_INDEX_TABLE).map_err(|err| VcsStoreError::Database {
            context: "open REF_INDEX_TABLE".to_string(),
            message: err.to_string(),
        })?;
        match table.get(key.as_str()).map_err(|err| VcsStoreError::Database {
            context: "get REF_INDEX_TABLE".to_string(),
            message: err.to_string(),
        })? {
            Some(guard) => {
                let rec: RefRecord =
                    serde_json::from_slice(guard.value()).map_err(|err| VcsStoreError::InvalidData {
                        context: "decode RefRecord".to_string(),
                        message: err.to_string(),
                    })?;
                Ok(Some(rec))
            }
            None => Ok(None),
        }
    }

    /// Reads an indexed [`JjOperation`] directly from Redb.
    pub fn read_indexed_jj_op(&self, repo: &str, op_id: &VcsDigest) -> Result<Option<JjOperation>, VcsStoreError> {
        let key = format!("{repo}\0{}", op_id.as_str());
        let tx = self.db.begin_read().map_err(|err| VcsStoreError::Database {
            context: "begin_read read_indexed_jj_op".to_string(),
            message: err.to_string(),
        })?;
        let table = tx.open_table(JJ_OP_TABLE).map_err(|err| VcsStoreError::Database {
            context: "open JJ_OP_TABLE".to_string(),
            message: err.to_string(),
        })?;
        match table.get(key.as_str()).map_err(|err| VcsStoreError::Database {
            context: "get JJ_OP_TABLE".to_string(),
            message: err.to_string(),
        })? {
            Some(guard) => {
                let op: JjOperation =
                    serde_json::from_slice(guard.value()).map_err(|err| VcsStoreError::InvalidData {
                        context: "decode JjOperation".to_string(),
                        message: err.to_string(),
                    })?;
                Ok(Some(op))
            }
            None => Ok(None),
        }
    }

    /// Reads an indexed [`CobRecord`] directly from Redb.
    pub fn read_indexed_cob(
        &self,
        repo: &str,
        cob_type: &str,
        object_id: &str,
    ) -> Result<Option<CobRecord>, VcsStoreError> {
        let key = format!("{repo}\0{cob_type}\0{object_id}");
        let tx = self.db.begin_read().map_err(|err| VcsStoreError::Database {
            context: "begin_read read_indexed_cob".to_string(),
            message: err.to_string(),
        })?;
        let table = tx.open_table(COB_INDEX_TABLE).map_err(|err| VcsStoreError::Database {
            context: "open COB_INDEX_TABLE".to_string(),
            message: err.to_string(),
        })?;
        match table.get(key.as_str()).map_err(|err| VcsStoreError::Database {
            context: "get COB_INDEX_TABLE".to_string(),
            message: err.to_string(),
        })? {
            Some(guard) => {
                let cob: CobRecord =
                    serde_json::from_slice(guard.value()).map_err(|err| VcsStoreError::InvalidData {
                        context: "decode CobRecord".to_string(),
                        message: err.to_string(),
                    })?;
                Ok(Some(cob))
            }
            None => Ok(None),
        }
    }
}
