use crate::*;

pub(crate) fn registry_contains_structural_ref(root: &CapabilityArtifactRoot, target_ref: &str) -> Result<bool> {
    for receipt in receipt_values(root)? {
        if molten_preserves_shell::contains_structural_content_ref(&receipt, target_ref)? {
            return Ok(true);
        }
    }
    Ok(false)
}

pub(crate) fn receipt_values(root: &CapabilityArtifactRoot) -> Result<Vec<IoValue>> {
    let db = ensure_index_tables(root)?;
    let read_txn = db.begin_read().map_err(index_error)?;
    let receipts = read_txn.open_table(INDEX_RECEIPTS).map_err(index_error)?;
    let mut values = Vec::new();
    for item in receipts.iter().map_err(index_error)? {
        let (_key, bytes) = item.map_err(index_error)?;
        push_bounded(
            &mut values,
            parse_canonical_bytes(bytes.value())?,
            MAX_ARTIFACT_RECEIPTS,
            "artifact registry receipts",
        )?;
    }
    Ok(values)
}

pub(crate) fn store_receipt(root: &CapabilityArtifactRoot, receipt_value: &IoValue) -> Result<()> {
    let db = ensure_index_tables(root)?;
    let write_txn = db.begin_write().map_err(index_error)?;
    store_receipt_in_tx(&write_txn, receipt_value)?;
    write_txn.commit().map_err(index_error)
}

pub(crate) fn store_receipt_in_tx(write_txn: &redb::WriteTransaction, receipt_value: &IoValue) -> Result<()> {
    let parsed = parse_artifact_receipt(receipt_value)?;
    let mut receipts = write_txn.open_table(INDEX_RECEIPTS).map_err(index_error)?;
    receipts
        .insert(parsed.receipt_ref.as_str(), canonical_bytes(receipt_value)?.as_slice())
        .map_err(index_error)?;
    Ok(())
}

pub(crate) fn clear_derived_index_tables_in_tx(write_txn: &redb::WriteTransaction) -> Result<()> {
    clear_bytes_table(write_txn, INDEX_DEPS)?;
    clear_bytes_table(write_txn, INDEX_REVERSE)?;
    clear_str_table(write_txn, INDEX_KIND)?;
    clear_str_table(write_txn, INDEX_SCHEMA)?;
    clear_str_table(write_txn, INDEX_EFFECT)?;
    clear_str_table(write_txn, INDEX_POLICY)?;
    clear_str_table(write_txn, INDEX_EVIDENCE)
}

pub(crate) fn clear_bytes_table(
    write_txn: &redb::WriteTransaction,
    table_definition: TableDef<&str, &[u8]>,
) -> Result<()> {
    let mut table = write_txn.open_table(table_definition).map_err(index_error)?;
    let keys = bytes_table_keys(&table)?;
    for key in keys {
        table.remove(key.as_str()).map_err(index_error)?;
    }
    Ok(())
}

pub(crate) fn clear_str_table(
    write_txn: &redb::WriteTransaction,
    table_definition: TableDef<&str, &str>,
) -> Result<()> {
    let mut table = write_txn.open_table(table_definition).map_err(index_error)?;
    let keys = str_table_keys(&table)?;
    for key in keys {
        table.remove(key.as_str()).map_err(index_error)?;
    }
    Ok(())
}

fn push_table_key(keys: &mut Vec<String>, key: &str, label: molten_preserves_shell::FieldLabel<'_>) -> Result<()> {
    push_bounded(keys, key.to_string(), MAX_ARTIFACT_RECORDS, label.0)
}

pub(crate) fn bytes_table_keys(table: &redb::Table<'_, &str, &[u8]>) -> Result<Vec<String>> {
    let mut keys = Vec::new();
    for item in table.iter().map_err(index_error)? {
        let (key, _) = item.map_err(index_error)?;
        push_table_key(&mut keys, key.value(), molten_preserves_shell::FieldLabel("artifact byte-table keys"))?;
    }
    Ok(keys)
}

pub(crate) fn str_table_keys(table: &redb::Table<'_, &str, &str>) -> Result<Vec<String>> {
    let mut keys = Vec::new();
    for item in table.iter().map_err(index_error)? {
        let (key, _) = item.map_err(index_error)?;
        push_table_key(&mut keys, key.value(), molten_preserves_shell::FieldLabel("artifact string-table keys"))?;
    }
    Ok(keys)
}

pub(crate) fn ensure_dirs(root: &CapabilityArtifactRoot) -> Result<()> {
    root.root().create_dir_all(&LocalStorePath::parse("chunks")?)
}

pub(crate) fn ensure_index_tables(root: &CapabilityArtifactRoot) -> Result<redb::Database> {
    ensure_dirs(root)?;
    let database_file = root.root().open_database_file(&LocalStorePath::parse(INDEX_FILE)?)?;
    let db = redb::Database::builder().create_file(database_file).map_err(index_error)?;
    let write_txn = db.begin_write().map_err(index_error)?;
    {
        write_txn.open_table(INDEX_ARTIFACTS).map_err(index_error)?;
        write_txn.open_table(INDEX_PAYLOADS).map_err(index_error)?;
        write_txn.open_table(INDEX_NAMES).map_err(index_error)?;
        write_txn.open_table(INDEX_DEPS).map_err(index_error)?;
        write_txn.open_table(INDEX_REVERSE).map_err(index_error)?;
        write_txn.open_table(INDEX_KIND).map_err(index_error)?;
        write_txn.open_table(INDEX_SCHEMA).map_err(index_error)?;
        write_txn.open_table(INDEX_EFFECT).map_err(index_error)?;
        write_txn.open_table(INDEX_POLICY).map_err(index_error)?;
        write_txn.open_table(INDEX_EVIDENCE).map_err(index_error)?;
        write_txn.open_table(INDEX_RECEIPTS).map_err(index_error)?;
    }
    write_txn.commit().map_err(index_error)?;
    debug_assert!(db.begin_read().is_ok());
    debug_assert!(!INDEX_FILE.is_empty());
    Ok(db)
}
