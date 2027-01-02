use super::super::*;

pub fn choreography_projection_key_input(input: &ChoreographyProjectionKeyInput<'_>) -> Result<KeyInput> {
    validate_ref(input.protocol_artifact_ref, crate::codec::FieldLabel("choreography protocol artifact ref"))?;
    validate_ref(input.role_ref, crate::codec::FieldLabel("choreography role ref"))?;
    validate_ref(input.closure_hash, crate::codec::FieldLabel("choreography closure hash"))?;
    validate_refs(input.dependency_refs, "choreography dependency ref")?;
    validate_ref(input.projector_ref, crate::codec::FieldLabel("choreography projector ref"))?;
    Ok(KeyInput {
        operation: "choreography-projection".to_string(),
        version: "v1".to_string(),
        input_ref: canonical_hash(&record("eval-cache-choreography-projection-input", vec![
            string(input.protocol_artifact_ref),
            string(input.role_ref),
        ]))?,
        dependency_closure_hash: input.closure_hash.to_string(),
        dependency_refs: input.dependency_refs.to_vec(),
        handler_profile_ref: None,
        policy_refs: input.policy_refs.to_vec(),
        capability_refs: Vec::new(),
        revocation_refs: Vec::new(),
        tool_ref: input.projector_ref.to_string(),
        tool_version: input.projector_version.to_string(),
        assumption_refs: Vec::new(),
        artifact_refs: vec![input.protocol_artifact_ref.to_string()],
        provenance_refs: vec![input.role_ref.to_string()],
        ..KeyInput::default()
    })
}

pub fn wasm_inspection_key_placeholder(input: &WasmInspectionKeyInput<'_>) -> Result<KeyInput> {
    validate_ref(input.module_artifact_ref, crate::codec::FieldLabel("wasm module artifact ref"))?;
    Ok(KeyInput {
        operation: "wasm-inspection".to_string(),
        version: "v1".to_string(),
        input_ref: input.module_artifact_ref.to_string(),
        dependency_closure_hash: canonical_hash(&record("eval-cache-wasm-closure", vec![string(
            input.module_artifact_ref,
        )]))?,
        dependency_refs: vec![input.module_artifact_ref.to_string()],
        handler_profile_ref: None,
        policy_refs: Vec::new(),
        capability_refs: Vec::new(),
        revocation_refs: Vec::new(),
        tool_ref: input.inspector_ref.to_string(),
        tool_version: input.inspector_version.to_string(),
        assumption_refs: Vec::new(),
        artifact_refs: vec![input.module_artifact_ref.to_string()],
        ..KeyInput::default()
    })
}

pub fn transcript_run_key_placeholder(input: &TranscriptRunKeyInput<'_>) -> Result<KeyInput> {
    validate_ref(input.transcript_ref, crate::codec::FieldLabel("transcript ref"))?;
    validate_ref(input.handler_profile_ref, crate::codec::FieldLabel("handler profile ref"))?;
    Ok(KeyInput {
        operation: "transcript-run".to_string(),
        version: "v1".to_string(),
        input_ref: input.transcript_ref.to_string(),
        dependency_closure_hash: input.closure_hash.to_string(),
        dependency_refs: input.dependency_refs.to_vec(),
        handler_profile_ref: Some(input.handler_profile_ref.to_string()),
        policy_refs: Vec::new(),
        capability_refs: Vec::new(),
        revocation_refs: Vec::new(),
        tool_ref: input.harness_ref.to_string(),
        tool_version: input.harness_version.to_string(),
        assumption_refs: Vec::new(),
        artifact_refs: vec![input.transcript_ref.to_string()],
        ..KeyInput::default()
    })
}

pub fn parse_receipt(value: &IoValue) -> Result<Receipt> {
    let fields = value
        .collect_simple_record("eval-cache-receipt-v1", Some(8))
        .ok_or_else(|| Failure::invalid_harness("expected <eval-cache-receipt-v1 ...>"))?;
    require_schema(&fields[0], EVAL_CACHE_RECEIPT_SCHEMA, crate::codec::FieldLabel("eval cache receipt"))?;
    let checks = parse_checks(&fields[7])?;
    if checks.is_empty() {
        return Err(Failure::invalid_harness("eval cache receipt missing checks"));
    }
    Ok(Receipt {
        receipt_ref: canonical_hash(value)?,
        operation: record_string(&fields[1], "operation")?,
        decision: record_string(&fields[2], "decision")?,
        key_ref: record_optional_ref(&fields[3], "key")?,
        value_ref: record_optional_ref(&fields[4], "value")?,
        value: value.clone(),
    })
}

pub(in super::super) fn read_key_value_pair(root: &Path, key_ref: &str) -> Result<Option<(Key, Value)>> {
    let db = ensure_index_tables(root)?;
    let read_txn = db.begin_read().map_err(index_error)?;
    let keys = read_txn.open_table(INDEX_KEYS).map_err(index_error)?;
    let values = read_txn.open_table(INDEX_VALUES).map_err(index_error)?;
    let Some(key_bytes) = keys.get(key_ref).map_err(index_error)? else {
        return Ok(None);
    };
    let Some(value_bytes) = values.get(key_ref).map_err(index_error)? else {
        return Ok(None);
    };
    let key = parse_key(&parse_canonical_bytes(key_bytes.value())?)?;
    let value = parse_value(&parse_canonical_bytes(value_bytes.value())?)?;
    Ok(Some((key, value)))
}

pub(in super::super) fn read_output(root: &Path, key_ref: &str, value: &Value) -> Result<Option<IoValue>> {
    match &value.output {
        OutputRef::None => Ok(None),
        OutputRef::Inline {
            output_ref,
            length_bytes,
        } => {
            let db = ensure_index_tables(root)?;
            let read_txn = db.begin_read().map_err(index_error)?;
            let outputs = read_txn.open_table(INDEX_OUTPUTS).map_err(index_error)?;
            let Some(bytes) = outputs.get(key_ref).map_err(index_error)? else {
                return Err(Failure::invalid_harness(format!("missing inline eval cache output for {key_ref}")));
            };
            let bytes = bytes.value().to_vec();
            if bytes.len() as u64 != *length_bytes {
                return Err(Failure::invalid_harness("eval cache inline output length mismatch"));
            }
            let output = parse_canonical_bytes(&bytes)?;
            let actual_ref = canonical_hash(&output)?;
            if &actual_ref != output_ref {
                return Err(Failure::invalid_harness(format!(
                    "eval cache output hash mismatch: got {actual_ref}, expected {output_ref}"
                )));
            }
            Ok(Some(output))
        }
        OutputRef::ContentRef {
            manifest_ref,
            output_ref,
            length_bytes,
        } => {
            let read = crate::blocks::read_object(&chunk_root(root), manifest_ref)?;
            if read.bytes.len() as u64 != *length_bytes {
                return Err(Failure::invalid_harness("eval cache content output length mismatch"));
            }
            let output = parse_canonical_bytes(&read.bytes)?;
            let actual_ref = canonical_hash(&output)?;
            if &actual_ref != output_ref {
                return Err(Failure::invalid_harness(format!(
                    "eval cache output hash mismatch: got {actual_ref}, expected {output_ref}"
                )));
            }
            Ok(Some(output))
        }
    }
}

pub(in super::super) fn store_key_value_in_tx(
    write_txn: &redb::WriteTransaction,
    key: &Key,
    value: &Value,
    output_bytes: Option<&[u8]>,
) -> Result<()> {
    {
        let mut keys = write_txn.open_table(INDEX_KEYS).map_err(index_error)?;
        keys.insert(key.key_ref.as_str(), canonical_bytes(&key.value)?.as_slice()).map_err(index_error)?;
    }
    {
        let mut values = write_txn.open_table(INDEX_VALUES).map_err(index_error)?;
        values
            .insert(key.key_ref.as_str(), canonical_bytes(&value.value)?.as_slice())
            .map_err(index_error)?;
    }
    if let (OutputRef::Inline { .. }, Some(output_bytes)) = (&value.output, output_bytes) {
        let mut outputs = write_txn.open_table(INDEX_OUTPUTS).map_err(index_error)?;
        outputs.insert(key.key_ref.as_str(), output_bytes).map_err(index_error)?;
    }
    store_derived_indexes_in_tx(write_txn, key, value)
}

pub(in super::super) struct IndexEntry<'a> {
    pub(in super::super) index_kind: &'a str,
    pub(in super::super) indexed: &'a str,
    pub(in super::super) key_ref: &'a str,
}

pub(in super::super) fn store_derived_indexes_in_tx(
    write_txn: &redb::WriteTransaction,
    key: &Key,
    value: &Value,
) -> Result<()> {
    let key_ref = key.key_ref.as_str();
    let single = [
        (INDEX_OPERATION, "operation", key.operation.as_str()),
        (INDEX_STATUS, "status", value.status.as_str()),
        (INDEX_TIER, "tier", value.tier.as_str()),
    ];
    for (table, index_kind, indexed) in single {
        insert_str_index(write_txn, table, IndexEntry {
            index_kind,
            indexed,
            key_ref,
        })?;
    }
    let slices: &[(TableDefinition<&str, &str>, &str, &[String])] = &[
        (INDEX_DEPENDENCY, "dependency", &key.dependency_refs),
        (INDEX_DEPENDENCY, "dependency", &value.dependency_refs),
        (INDEX_POLICY, "policy", &key.policy_refs),
        (INDEX_POLICY, "policy", &value.policy_refs),
        (INDEX_CAPABILITY, "capability", &key.capability_refs),
        (INDEX_REVOCATION, "revocation", &key.revocation_refs),
        (INDEX_EVIDENCE, "evidence", &value.evidence_refs),
    ];
    for &(table, index_kind, values) in slices {
        for indexed in values {
            insert_str_index(write_txn, table, IndexEntry {
                index_kind,
                indexed,
                key_ref,
            })?;
        }
    }
    Ok(())
}

pub(in super::super) fn insert_str_index(
    write_txn: &redb::WriteTransaction,
    table: TableDefinition<&str, &str>,
    entry: IndexEntry<'_>,
) -> Result<()> {
    let index_key = canonical_hash(&record("eval-cache-index-key", vec![
        string(entry.index_kind),
        string(entry.indexed),
        string(entry.key_ref),
    ]))?;
    let mut table = write_txn.open_table(table).map_err(index_error)?;
    table.insert(index_key.as_str(), entry.key_ref).map_err(index_error)?;
    Ok(())
}

pub(in super::super) fn store_and_return_receipt(root: &Path, input: &ReceiptValueInput<'_>) -> Result<IoValue> {
    let receipt = receipt_value(input)?;
    let db = ensure_index_tables(root)?;
    let write_txn = db.begin_write().map_err(index_error)?;
    store_receipt_in_tx(&write_txn, &receipt)?;
    write_txn.commit().map_err(index_error)?;
    Ok(receipt)
}

pub(in super::super) fn store_receipt_in_tx(write_txn: &redb::WriteTransaction, receipt: &IoValue) -> Result<()> {
    let parsed = parse_receipt(receipt)?;
    let mut receipts = write_txn.open_table(INDEX_RECEIPTS).map_err(index_error)?;
    receipts
        .insert(parsed.receipt_ref.as_str(), canonical_bytes(receipt)?.as_slice())
        .map_err(index_error)?;
    Ok(())
}

pub(in super::super) fn tombstone_reason(root: &Path, key_ref: &str) -> Result<Option<String>> {
    let db = ensure_index_tables(root)?;
    let read_txn = db.begin_read().map_err(index_error)?;
    let tombstones = read_txn.open_table(INDEX_TOMBSTONES).map_err(index_error)?;
    Ok(tombstones.get(key_ref).map_err(index_error)?.map(|value| value.value().to_string()))
}

pub(in super::super) fn receipt_value(input: &ReceiptValueInput<'_>) -> Result<IoValue> {
    validate_non_empty(input.operation, crate::codec::FieldLabel("eval cache receipt operation"))?;
    if !matches!(input.decision, "pass" | "deny") {
        return Err(Failure::invalid_harness(format!("unsupported eval cache receipt decision {}", input.decision)));
    }
    if let Some(key_ref) = input.key_ref {
        validate_ref(key_ref, crate::codec::FieldLabel("eval cache receipt key ref"))?;
    }
    if let Some(value_ref) = input.value_ref {
        validate_ref(value_ref, crate::codec::FieldLabel("eval cache receipt value ref"))?;
    }
    validate_refs(input.refs, "eval cache receipt ref")?;
    Ok(record("eval-cache-receipt-v1", vec![
        string(EVAL_CACHE_RECEIPT_SCHEMA),
        record("operation", vec![string(input.operation)]),
        record("decision", vec![string(input.decision)]),
        record("key", vec![optional_ref_value(input.key_ref)]),
        record("value", vec![optional_ref_value(input.value_ref)]),
        record("refs", vec![refs_sequence(&sorted_unique(input.refs))]),
        record("diagnostics", vec![sequence(input.diagnostics.iter().map(string).collect())]),
        checks_value_from_pairs(input.checks),
    ]))
}
