use super::*;

pub fn parse_operation_id(value: &IoValue) -> Result<OperationId> {
    let fields = value
        .collect_simple_record("operation-id-v1", Some(9))
        .ok_or_else(|| MoltenError::invalid_harness("expected <operation-id-v1 ...>"))?;
    require_schema(&fields[0], molten_preserves_shell::DELIVERY_OPERATION_ID_SCHEMA, "delivery operation id schema")?;
    let input = OperationIdInput {
        scope_ref: record_ref(&fields[1], "scope")?,
        producer: record_string(&fields[2], "producer")?,
        consumer: record_string(&fields[3], "consumer")?,
        sequence: record_u64(&fields[4], "sequence")?,
        intent: record_string(&fields[5], "intent")?,
        payload_ref: record_ref(&fields[6], "payload")?,
        policy_refs: record_ref_sequence(&fields[7], "policy")?,
    };
    validate_operation_input(&input)?;
    require_check(&parse_checks(&fields[8])?, "canonical-operation-ref", "delivery operation id")?;
    Ok(OperationId {
        operation_ref: molten_preserves_shell::canonical_hash(value)?,
        scope_ref: input.scope_ref,
        producer: input.producer,
        consumer: input.consumer,
        sequence: input.sequence,
        intent: input.intent,
        payload_ref: input.payload_ref,
        policy_refs: input.policy_refs,
        value: value.clone(),
    })
}

pub fn window_value(
    scope_profile: &str,
    scope_ref: &str,
    next_sequence: u64,
    lowest_retained: u64,
    retention_refs: &[String],
) -> Result<IoValue> {
    validate_scope_profile(scope_profile)?;
    require_ref(scope_ref, "delivery window scope ref")?;
    validate_refs(retention_refs, "delivery retention ref")?;
    if lowest_retained == 0 || next_sequence == 0 || lowest_retained > next_sequence {
        return Err(MoltenError::invalid_harness("invalid delivery window sequence bounds"));
    }
    Ok(record("delivery-window-v1", vec![
        string(molten_preserves_shell::DELIVERY_WINDOW_SCHEMA),
        record("scope", vec![string(scope_ref)]),
        record("profile", vec![string(scope_profile)]),
        record("next-sequence", vec![molten_preserves_shell::u64_value(next_sequence)]),
        record("lowest-retained", vec![molten_preserves_shell::u64_value(lowest_retained)]),
        record("retention", vec![strings_sequence(retention_refs)]),
        checks_value(&[("dedup-window-scoped", "pass"), ("retention-pinned", "pass")]),
    ]))
}

pub fn parse_window(value: &IoValue) -> Result<Window> {
    let fields = value
        .collect_simple_record("delivery-window-v1", Some(7))
        .ok_or_else(|| MoltenError::invalid_harness("expected <delivery-window-v1 ...>"))?;
    require_schema(&fields[0], molten_preserves_shell::DELIVERY_WINDOW_SCHEMA, "delivery window schema")?;
    let scope_ref = record_ref(&fields[1], "scope")?;
    let scope_profile = record_string(&fields[2], "profile")?;
    let next_sequence = record_u64(&fields[3], "next-sequence")?;
    let lowest_retained = record_u64(&fields[4], "lowest-retained")?;
    let retention_refs = record_ref_sequence(&fields[5], "retention")?;
    validate_scope_profile(&scope_profile)?;
    if lowest_retained == 0 || next_sequence == 0 || lowest_retained > next_sequence {
        return Err(MoltenError::invalid_harness("invalid parsed delivery window sequence bounds"));
    }
    require_check(&parse_checks(&fields[6])?, "dedup-window-scoped", "delivery window")?;
    Ok(Window {
        window_ref: molten_preserves_shell::canonical_hash(value)?,
        scope_ref,
        scope_profile,
        next_sequence,
        lowest_retained,
        retention_refs,
        value: value.clone(),
    })
}

pub(super) fn ensure_store_tables(root: &std::path::Path) -> Result<redb::Database> {
    let root = molten_local_materialization::local_store::DeliveryStoreRoot::open(root)?;
    ensure_store_tables_with_root(&root)
}

pub(super) fn ensure_store_tables_with_root(
    root: &molten_local_materialization::local_store::DeliveryStoreRoot,
) -> Result<redb::Database> {
    let path = molten_local_materialization::local_store::Locator::parse(STORE_FILE)?;
    let file = root.root().open_database_file(&path)?;
    let db = redb::Database::builder().create_file(file).map_err(store_error)?;
    let write_txn = db.begin_write().map_err(store_error)?;
    {
        write_txn.open_table(STORE_WINDOWS).map_err(store_error)?;
        write_txn.open_table(STORE_ENTRIES).map_err(store_error)?;
        write_txn.open_table(STORE_RECEIPTS).map_err(store_error)?;
        write_txn.open_table(STORE_PINS).map_err(store_error)?;
    }
    write_txn.commit().map_err(store_error)?;
    Ok(db)
}

pub(super) fn store_error(error: impl std::fmt::Display) -> MoltenError {
    MoltenError::invalid_harness(format!("delivery idempotency redb store error: {error}"))
}

pub(super) fn strings_sequence(values: &[String]) -> IoValue {
    molten_preserves_shell::sequence(values.iter().map(string).collect())
}

pub(super) fn optional_ref_value(reference: Option<&str>) -> IoValue {
    reference.map_or_else(|| record("none", Vec::new()), |value| record("some", vec![string(value)]))
}

pub(super) fn checks_value(checks: &[(&str, &str)]) -> IoValue {
    record("checks", vec![molten_preserves_shell::sequence(
        checks.iter().map(|(name, status)| record("check", vec![string(name), string(status)])).collect(),
    )])
}

pub(super) fn parse_checks(value: &Value<IoValue>) -> Result<Vec<(String, String)>> {
    let value = molten_preserves_shell::value_to_iovalue(value);
    let fields = value
        .collect_simple_record("checks", Some(1))
        .ok_or_else(|| MoltenError::invalid_harness("expected checks record"))?;
    let entries = fields[0]
        .collect_sequence()
        .ok_or_else(|| MoltenError::invalid_harness("expected checks sequence"))?;
    let mut checks = Vec::with_capacity(entries.len());
    for entry in entries.iter() {
        let check_value = molten_preserves_shell::value_to_iovalue(entry);
        let check_fields = check_value
            .collect_simple_record("check", Some(2))
            .ok_or_else(|| MoltenError::invalid_harness("expected check record"))?;
        checks.push((
            required_string(&check_fields[0], "check name")?,
            required_string(&check_fields[1], "check status")?,
        ));
    }
    Ok(checks)
}

pub(super) fn require_check(checks: &[(String, String)], name: &str, label: &str) -> Result<()> {
    if checks.iter().any(|(check_name, status)| check_name == name && status == "pass") {
        Ok(())
    } else {
        Err(MoltenError::invalid_harness(format!("{label} missing pass check {name}")))
    }
}

pub(super) fn record_ref(value: &Value<IoValue>, label: &str) -> Result<String> {
    let reference = record_string(value, label)?;
    require_ref(&reference, label)?;
    Ok(reference)
}

pub(super) fn record_optional_ref(value: &Value<IoValue>, label: &str) -> Result<Option<String>> {
    let value = molten_preserves_shell::value_to_iovalue(value);
    let fields = value
        .collect_simple_record(label, Some(1))
        .ok_or_else(|| MoltenError::invalid_harness(format!("expected <{label} ...>")))?;
    let inner = molten_preserves_shell::value_to_iovalue(&fields[0]);
    if inner.collect_simple_record("none", Some(0)).is_some() {
        return Ok(None);
    }
    let some = inner
        .collect_simple_record("some", Some(1))
        .ok_or_else(|| MoltenError::invalid_harness(format!("expected optional ref for {label}")))?;
    let reference = required_string(&some[0], label)?;
    require_ref(&reference, label)?;
    Ok(Some(reference))
}

pub(super) fn record_ref_sequence(value: &Value<IoValue>, label: &str) -> Result<Vec<String>> {
    let refs = record_string_sequence(value, label)?;
    validate_refs(&refs, label)?;
    Ok(refs)
}

pub(super) fn record_string_sequence(value: &Value<IoValue>, label: &str) -> Result<Vec<String>> {
    let value = molten_preserves_shell::value_to_iovalue(value);
    let fields = value
        .collect_simple_record(label, Some(1))
        .ok_or_else(|| MoltenError::invalid_harness(format!("expected <{label} ...>")))?;
    let entries = fields[0]
        .collect_sequence()
        .ok_or_else(|| MoltenError::invalid_harness(format!("expected sequence for {label}")))?;
    entries.iter().map(|entry| required_string(entry, label)).collect()
}

pub(super) fn record_string(value: &Value<IoValue>, label: &str) -> Result<String> {
    let value = molten_preserves_shell::value_to_iovalue(value);
    let fields = value
        .collect_simple_record(label, Some(1))
        .ok_or_else(|| MoltenError::invalid_harness(format!("expected <{label} ...>")))?;
    required_string(&fields[0], label)
}

pub(super) fn record_u64(value: &Value<IoValue>, label: &str) -> Result<u64> {
    let value = molten_preserves_shell::value_to_iovalue(value);
    let fields = value
        .collect_simple_record(label, Some(1))
        .ok_or_else(|| MoltenError::invalid_harness(format!("expected <{label} ...>")))?;
    fields[0]
        .as_u64()
        .ok_or_else(|| MoltenError::invalid_harness(format!("expected u64 for {label}")))?
        .map_err(|error| MoltenError::invalid_harness(format!("u64 out of range for {label}: {error}")))
}

pub(super) fn require_schema(value: &Value<IoValue>, expected: &str, label: &str) -> Result<()> {
    let actual = required_string(value, label)?;
    if actual == expected {
        Ok(())
    } else {
        Err(MoltenError::invalid_harness(format!("expected {label} {expected}, got {actual}")))
    }
}

pub(super) fn required_string(value: &Value<IoValue>, label: &str) -> Result<String> {
    value
        .as_string()
        .map(|value| value.into_owned())
        .ok_or_else(|| MoltenError::invalid_harness(format!("expected string for {label}")))
}
