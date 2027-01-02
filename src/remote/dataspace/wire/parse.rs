use super::super::*;

pub(in super::super) fn parse_delivery_log_entry(value: &Value<IoValue>) -> Result<Delivery> {
    let value = value_to_iovalue(value);
    let (fields, has_operation_ref, has_idempotency_receipt) =
        if let Some(fields) = value.collect_simple_record("entry", Some(5)) {
            (fields, true, true)
        } else if let Some(fields) = value.collect_simple_record("entry", Some(4)) {
            (fields, true, false)
        } else {
            (
                value
                    .collect_simple_record("entry", Some(3))
                    .ok_or_else(|| Failure::invalid_harness("expected remote dataspace delivery log entry"))?,
                false,
                false,
            )
        };
    let _index = fields[0]
        .as_u64()
        .ok_or_else(|| Failure::invalid_harness("expected u64 delivery log entry index"))?
        .map_err(|error| Failure::invalid_harness(format!("u64 out of range for delivery log entry: {error}")))?;
    let envelope_value = record_iovalue(&fields[1], "envelope")?;
    let receipt_value = record_iovalue(&fields[2], "transport-receipt")?;
    let envelope = parse_envelope(&envelope_value)?;
    if has_operation_ref {
        let operation_ref = record_string(&fields[3], "operation-ref")?;
        if operation_ref != envelope.operation_ref {
            return Err(Failure::invalid_harness("remote delivery log operation ref mismatch"));
        }
    }
    if has_idempotency_receipt {
        let receipt_value = record_iovalue(&fields[4], "idempotency-receipt")?;
        let receipt = crate::dedupe::parse_receipt(&receipt_value)?;
        if receipt.operation_ref != envelope.operation_ref {
            return Err(Failure::invalid_harness("remote delivery log idempotency receipt mismatch"));
        }
        validate_replay_idempotency_receipt(&receipt)?;
    }
    debug_assert!(!envelope.envelope_ref.is_empty());
    debug_assert!(!envelope.operation_ref.is_empty());
    Ok(Delivery {
        envelope,
        receipt_value,
    })
}

pub(in super::super) fn record_iovalue(value: &Value<IoValue>, label: &str) -> Result<IoValue> {
    let value = value_to_iovalue(value);
    let fields = value
        .collect_simple_record(label, Some(1))
        .ok_or_else(|| Failure::invalid_harness(format!("expected <{label} ...>")))?;
    Ok(value_to_iovalue(&fields[0]))
}

pub(in super::super) fn record_bool(value: &Value<IoValue>, label: &str) -> Result<bool> {
    let value = value_to_iovalue(value);
    let fields = value
        .collect_simple_record(label, Some(1))
        .ok_or_else(|| Failure::invalid_harness(format!("expected <{label} ...>")))?;
    fields[0].as_boolean().ok_or_else(|| Failure::invalid_harness(format!("expected bool for {label}")))
}

pub(in super::super) fn record_u64(value: &Value<IoValue>, label: &str) -> Result<u64> {
    let value = value_to_iovalue(value);
    let fields = value
        .collect_simple_record(label, Some(1))
        .ok_or_else(|| Failure::invalid_harness(format!("expected <{label} ...>")))?;
    fields[0]
        .as_u64()
        .ok_or_else(|| Failure::invalid_harness(format!("expected u64 for {label}")))?
        .map_err(|error| Failure::invalid_harness(format!("u64 out of range for {label}: {error}")))
}

pub(in super::super) fn record_string(value: &Value<IoValue>, label: &str) -> Result<String> {
    let value = value_to_iovalue(value);
    let fields = value
        .collect_simple_record(label, Some(1))
        .ok_or_else(|| Failure::invalid_harness(format!("expected <{label} ...>")))?;
    required_string(&fields[0], label)
}

pub(in super::super) fn record_string_sequence(value: &Value<IoValue>, label: &str) -> Result<Vec<String>> {
    field_sequence(value, label)?.iter().map(|value| required_string(value, label)).collect()
}

pub(in super::super) fn field_sequence(value: &Value<IoValue>, label: &str) -> Result<Vec<Value<IoValue>>> {
    let value = value_to_iovalue(value);
    let fields = value
        .collect_simple_record(label, Some(1))
        .ok_or_else(|| Failure::invalid_harness(format!("expected <{label} ...>")))?;
    let values = fields[0]
        .collect_sequence()
        .ok_or_else(|| Failure::invalid_harness(format!("expected sequence for {label}")))?;
    Ok(values.iter().cloned().collect())
}

pub(in super::super) fn require_schema(value: &Value<IoValue>, expected: &str, field: FieldTag<'_>) -> Result<()> {
    let actual = required_string(value, field.0)?;
    if actual != expected {
        return Err(Failure::invalid_harness(format!("expected {} {expected}, got {actual}", field.0)));
    }
    Ok(())
}

pub(in super::super) fn required_string(value: &Value<IoValue>, field: &str) -> Result<String> {
    value
        .as_string()
        .map(|value| value.into_owned())
        .ok_or_else(|| Failure::invalid_harness(format!("expected string for {field}")))
}
