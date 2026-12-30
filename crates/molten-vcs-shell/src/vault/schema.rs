//! Redb table schema, initialization, snapshot loading, and atomic state/index persistence.

use redb::ReadableDatabase;

pub(super) const STATE_SNAPSHOT_TABLE: redb::TableDefinition<&str, &[u8]> =
    redb::TableDefinition::new("vcs_state_snapshot_v1");
pub(super) const REF_INDEX_TABLE: redb::TableDefinition<&str, &[u8]> = redb::TableDefinition::new("vcs_ref_index_v1");
pub(super) const JJ_OP_TABLE: redb::TableDefinition<&str, &[u8]> = redb::TableDefinition::new("vcs_jj_ops_v1");
pub(super) const COB_INDEX_TABLE: redb::TableDefinition<&str, &[u8]> = redb::TableDefinition::new("vcs_cob_index_v1");
pub(super) const GIT_TO_ASPEN_TABLE: redb::TableDefinition<&str, &str> =
    redb::TableDefinition::new("vcs_git_to_aspen_v1");
pub(super) const ASPEN_TO_GIT_TABLE: redb::TableDefinition<&str, &str> =
    redb::TableDefinition::new("vcs_aspen_to_git_v1");
pub(super) const TREE_OBJECTS_TABLE: redb::TableDefinition<&str, &[u8]> =
    redb::TableDefinition::new("vcs_tree_objects_v1");
pub(super) const COMMIT_OBJECTS_TABLE: redb::TableDefinition<&str, &[u8]> =
    redb::TableDefinition::new("vcs_commit_objects_v1");

const STATE_SNAPSHOT_KEY: &str = "current";

pub(super) fn initialize_tables(db: &redb::Database) -> Result<(), super::fault::VcsStoreError> {
    let tx = db.begin_write().map_err(|err| super::fault::VcsStoreError::Database {
        context: "initialize_tables begin_write".to_string(),
        message: err.to_string(),
    })?;
    let _ = tx.open_table(STATE_SNAPSHOT_TABLE).map_err(|err| super::fault::VcsStoreError::Database {
        context: "init STATE_SNAPSHOT_TABLE".to_string(),
        message: err.to_string(),
    })?;
    let _ = tx.open_table(REF_INDEX_TABLE).map_err(|err| super::fault::VcsStoreError::Database {
        context: "init REF_INDEX_TABLE".to_string(),
        message: err.to_string(),
    })?;
    let _ = tx.open_table(JJ_OP_TABLE).map_err(|err| super::fault::VcsStoreError::Database {
        context: "init JJ_OP_TABLE".to_string(),
        message: err.to_string(),
    })?;
    let _ = tx.open_table(COB_INDEX_TABLE).map_err(|err| super::fault::VcsStoreError::Database {
        context: "init COB_INDEX_TABLE".to_string(),
        message: err.to_string(),
    })?;
    let _ = tx.open_table(GIT_TO_ASPEN_TABLE).map_err(|err| super::fault::VcsStoreError::Database {
        context: "init GIT_TO_ASPEN_TABLE".to_string(),
        message: err.to_string(),
    })?;
    let _ = tx.open_table(ASPEN_TO_GIT_TABLE).map_err(|err| super::fault::VcsStoreError::Database {
        context: "init ASPEN_TO_GIT_TABLE".to_string(),
        message: err.to_string(),
    })?;
    let _ = tx.open_table(TREE_OBJECTS_TABLE).map_err(|err| super::fault::VcsStoreError::Database {
        context: "init TREE_OBJECTS_TABLE".to_string(),
        message: err.to_string(),
    })?;
    let _ = tx.open_table(COMMIT_OBJECTS_TABLE).map_err(|err| super::fault::VcsStoreError::Database {
        context: "init COMMIT_OBJECTS_TABLE".to_string(),
        message: err.to_string(),
    })?;
    tx.commit().map_err(|err| super::fault::VcsStoreError::Database {
        context: "initialize_tables commit".to_string(),
        message: err.to_string(),
    })?;
    Ok(())
}

pub(super) fn load_state_snapshot(
    db: &redb::Database,
) -> Result<molten_vcs_core::VcsStateMachine, super::fault::VcsStoreError> {
    let tx = db.begin_read().map_err(|err| super::fault::VcsStoreError::Database {
        context: "load_state_snapshot begin_read".to_string(),
        message: err.to_string(),
    })?;
    let table = tx.open_table(STATE_SNAPSHOT_TABLE).map_err(|err| super::fault::VcsStoreError::Database {
        context: "open STATE_SNAPSHOT_TABLE".to_string(),
        message: err.to_string(),
    })?;
    match table.get(STATE_SNAPSHOT_KEY).map_err(|err| super::fault::VcsStoreError::Database {
        context: "get STATE_SNAPSHOT_KEY".to_string(),
        message: err.to_string(),
    })? {
        Some(guard) => Ok(molten_vcs_core::VcsStateMachine::decode_snapshot_preserves(guard.value())?),
        None => Ok(molten_vcs_core::VcsStateMachine::new(molten_vcs_core::ProtectedBranchPolicy::standard())),
    }
}

pub(super) fn persist_state_and_indices(
    db: &redb::Database,
    state: &molten_vcs_core::VcsStateMachine,
) -> Result<(), super::fault::VcsStoreError> {
    let snapshot_bytes = state.encode_snapshot_preserves()?;
    let tx = db.begin_write().map_err(|err| super::fault::VcsStoreError::Database {
        context: "persist_state begin_write".to_string(),
        message: err.to_string(),
    })?;
    {
        let mut snap_tbl =
            tx.open_table(STATE_SNAPSHOT_TABLE).map_err(|err| super::fault::VcsStoreError::Database {
                context: "open STATE_SNAPSHOT_TABLE".to_string(),
                message: err.to_string(),
            })?;
        snap_tbl.insert(STATE_SNAPSHOT_KEY, snapshot_bytes.as_slice()).map_err(|err| {
            super::fault::VcsStoreError::Database {
                context: "insert STATE_SNAPSHOT_KEY".to_string(),
                message: err.to_string(),
            }
        })?;

        let mut ref_tbl = tx.open_table(REF_INDEX_TABLE).map_err(|err| super::fault::VcsStoreError::Database {
            context: "open REF_INDEX_TABLE".to_string(),
            message: err.to_string(),
        })?;
        for ((repo, ref_name), rec) in &state.refs {
            let key = format!("{repo}\0{ref_name}");
            let val = serde_json::to_vec(rec).map_err(|err| super::fault::VcsStoreError::InvalidData {
                context: "encode RefRecord".to_string(),
                message: err.to_string(),
            })?;
            ref_tbl.insert(key.as_str(), val.as_slice()).map_err(|err| super::fault::VcsStoreError::Database {
                context: "insert REF_INDEX_TABLE".to_string(),
                message: err.to_string(),
            })?;
        }

        let mut jj_tbl = tx.open_table(JJ_OP_TABLE).map_err(|err| super::fault::VcsStoreError::Database {
            context: "open JJ_OP_TABLE".to_string(),
            message: err.to_string(),
        })?;
        for (repo, log_state) in &state.jj_ops {
            for (op_id, op) in &log_state.operations {
                let key = format!("{repo}\0{}", op_id.as_str());
                let val = serde_json::to_vec(op).map_err(|err| super::fault::VcsStoreError::InvalidData {
                    context: "encode JjOperation".to_string(),
                    message: err.to_string(),
                })?;
                jj_tbl.insert(key.as_str(), val.as_slice()).map_err(|err| super::fault::VcsStoreError::Database {
                    context: "insert JJ_OP_TABLE".to_string(),
                    message: err.to_string(),
                })?;
            }
        }

        let mut cob_tbl = tx.open_table(COB_INDEX_TABLE).map_err(|err| super::fault::VcsStoreError::Database {
            context: "open COB_INDEX_TABLE".to_string(),
            message: err.to_string(),
        })?;
        for ((repo, cob_type, object_id), cob) in &state.cobs {
            let key = format!("{repo}\0{cob_type}\0{object_id}");
            let val = serde_json::to_vec(cob).map_err(|err| super::fault::VcsStoreError::InvalidData {
                context: "encode CobRecord".to_string(),
                message: err.to_string(),
            })?;
            cob_tbl.insert(key.as_str(), val.as_slice()).map_err(|err| super::fault::VcsStoreError::Database {
                context: "insert COB_INDEX_TABLE".to_string(),
                message: err.to_string(),
            })?;
        }
    }
    tx.commit().map_err(|err| super::fault::VcsStoreError::Database {
        context: "persist_state commit".to_string(),
        message: err.to_string(),
    })?;
    Ok(())
}
