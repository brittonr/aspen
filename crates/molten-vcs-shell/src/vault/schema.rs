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

fn db_err(context: &str, err: impl core::fmt::Display) -> super::fault::RepositoryStoreError {
    super::fault::RepositoryStoreError::Database {
        context: context.to_string(),
        message: err.to_string(),
    }
}

pub(super) fn initialize_tables(db: &redb::Database) -> Result<(), super::fault::RepositoryStoreError> {
    let tx = db.begin_write().map_err(|err| db_err("initialize_tables begin_write", err))?;
    let _ = tx.open_table(STATE_SNAPSHOT_TABLE).map_err(|err| db_err("init STATE_SNAPSHOT_TABLE", err))?;
    let _ = tx.open_table(REF_INDEX_TABLE).map_err(|err| db_err("init REF_INDEX_TABLE", err))?;
    let _ = tx.open_table(JJ_OP_TABLE).map_err(|err| db_err("init JJ_OP_TABLE", err))?;
    let _ = tx.open_table(COB_INDEX_TABLE).map_err(|err| db_err("init COB_INDEX_TABLE", err))?;
    let _ = tx.open_table(GIT_TO_ASPEN_TABLE).map_err(|err| db_err("init GIT_TO_ASPEN_TABLE", err))?;
    let _ = tx.open_table(ASPEN_TO_GIT_TABLE).map_err(|err| db_err("init ASPEN_TO_GIT_TABLE", err))?;
    let _ = tx.open_table(TREE_OBJECTS_TABLE).map_err(|err| db_err("init TREE_OBJECTS_TABLE", err))?;
    let _ = tx.open_table(COMMIT_OBJECTS_TABLE).map_err(|err| db_err("init COMMIT_OBJECTS_TABLE", err))?;
    tx.commit().map_err(|err| db_err("initialize_tables commit", err))?;
    Ok(())
}

pub(super) fn load_state_snapshot(
    db: &redb::Database,
) -> Result<molten_vcs_core::RepositoryStateMachine, super::fault::RepositoryStoreError> {
    let tx = db.begin_read().map_err(|err| db_err("load_state_snapshot begin_read", err))?;
    let table = tx.open_table(STATE_SNAPSHOT_TABLE).map_err(|err| db_err("open STATE_SNAPSHOT_TABLE", err))?;
    match table.get(STATE_SNAPSHOT_KEY).map_err(|err| db_err("get STATE_SNAPSHOT_KEY", err))? {
        Some(guard) => Ok(molten_vcs_core::RepositoryStateMachine::decode_snapshot_preserves(guard.value())?),
        None => Ok(molten_vcs_core::RepositoryStateMachine::new(molten_vcs_core::ProtectedBranchPolicy::standard())),
    }
}

pub(super) fn persist_state_and_indices(
    db: &redb::Database,
    state: &molten_vcs_core::RepositoryStateMachine,
) -> Result<(), super::fault::RepositoryStoreError> {
    let snapshot_bytes = state.encode_snapshot_preserves()?;
    let tx = db.begin_write().map_err(|err| db_err("persist_state begin_write", err))?;
    {
        let mut snap_tbl =
            tx.open_table(STATE_SNAPSHOT_TABLE).map_err(|err| db_err("open STATE_SNAPSHOT_TABLE", err))?;
        snap_tbl
            .insert(STATE_SNAPSHOT_KEY, snapshot_bytes.as_slice())
            .map_err(|err| db_err("insert STATE_SNAPSHOT_KEY", err))?;
        persist_ref_index(&tx, state)?;
        persist_jj_op_index(&tx, state)?;
        persist_cob_index(&tx, state)?;
    }
    tx.commit().map_err(|err| db_err("persist_state commit", err))?;
    Ok(())
}

fn encode_index_json_into<T: serde::Serialize>(
    context: &str,
    value: &T,
    buf: &mut Vec<u8>,
) -> Result<(), super::fault::RepositoryStoreError> {
    buf.clear();
    serde_json::to_writer(buf, value).map_err(|err| super::fault::RepositoryStoreError::InvalidData {
        context: context.to_string(),
        message: err.to_string(),
    })
}

fn persist_ref_index(
    tx: &redb::WriteTransaction,
    state: &molten_vcs_core::RepositoryStateMachine,
) -> Result<(), super::fault::RepositoryStoreError> {
    let mut ref_tbl = tx.open_table(REF_INDEX_TABLE).map_err(|err| db_err("open REF_INDEX_TABLE", err))?;
    let mut key = String::new();
    let mut val = Vec::new();
    for ((repo, ref_name), rec) in &state.refs {
        key.clear();
        key.push_str(repo);
        key.push('\0');
        key.push_str(ref_name);
        encode_index_json_into("encode RefRecord", rec, &mut val)?;
        ref_tbl.insert(key.as_str(), val.as_slice()).map_err(|err| db_err("insert REF_INDEX_TABLE", err))?;
    }
    Ok(())
}

fn persist_jj_op_index(
    tx: &redb::WriteTransaction,
    state: &molten_vcs_core::RepositoryStateMachine,
) -> Result<(), super::fault::RepositoryStoreError> {
    let mut jj_tbl = tx.open_table(JJ_OP_TABLE).map_err(|err| db_err("open JJ_OP_TABLE", err))?;
    let mut key = String::new();
    let mut val = Vec::new();
    for (repo, log_state) in &state.jj_ops {
        for (op_id, op) in &log_state.operations {
            key.clear();
            key.push_str(repo);
            key.push('\0');
            key.push_str(op_id.as_str());
            encode_index_json_into("encode JjOperation", op, &mut val)?;
            jj_tbl.insert(key.as_str(), val.as_slice()).map_err(|err| db_err("insert JJ_OP_TABLE", err))?;
        }
    }
    Ok(())
}

fn persist_cob_index(
    tx: &redb::WriteTransaction,
    state: &molten_vcs_core::RepositoryStateMachine,
) -> Result<(), super::fault::RepositoryStoreError> {
    let mut cob_tbl = tx.open_table(COB_INDEX_TABLE).map_err(|err| db_err("open COB_INDEX_TABLE", err))?;
    let mut key = String::new();
    let mut val = Vec::new();
    for ((repo, cob_type, object_id), cob) in &state.cobs {
        key.clear();
        key.push_str(repo);
        key.push('\0');
        key.push_str(cob_type);
        key.push('\0');
        key.push_str(object_id);
        encode_index_json_into("encode CobRecord", cob, &mut val)?;
        cob_tbl.insert(key.as_str(), val.as_slice()).map_err(|err| db_err("insert COB_INDEX_TABLE", err))?;
    }
    Ok(())
}
