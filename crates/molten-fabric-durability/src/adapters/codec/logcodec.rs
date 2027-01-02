use crate::adapters::*;

pub(in crate::adapters) fn encode_log_record(record: &LogRecord) -> molten_node_host::error::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    push_byte(&mut bytes, encode_level(record.durability));
    push_blob(&mut bytes, record.value_ref.as_bytes())?;
    push_blob(&mut bytes, &record.value)?;
    Ok(bytes)
}

pub(in crate::adapters) struct LogRecordDecodeInput<'a> {
    pub sequence: u64,
    pub bytes: &'a [u8],
    pub profile: &'a DurableStateProfile,
    pub durable_bytes: u64,
    pub quota_bytes: u64,
}

pub(in crate::adapters) fn decode_log_record(
    input: LogRecordDecodeInput<'_>,
) -> molten_node_host::error::Result<(LogRecord, u64)> {
    let mut cursor = ByteCursor::new(input.bytes);
    let durability = decode_level(cursor.take_byte()?)?;
    let value_ref_bytes = cursor.take_blob()?;
    if value_ref_bytes.len() > MAX_DURABILITY_TEXT_BYTES {
        return Err(adapter_validation_error("restore", &[DurabilityIssue::MalformedContentRef("value-ref")]));
    }
    let value_ref = std::str::from_utf8(value_ref_bytes).map_err(|error| {
        molten_node_host::error::Failure::invalid_harness(format!("durable adapter string is not UTF-8: {error}"))
    })?;
    let value = cursor.take_blob()?;
    cursor.finish()?;
    let value_bytes = byte_count(value.len())?;
    if value_bytes > input.profile.max_operation_bytes {
        return Err(adapter_validation_error("restore", &[DurabilityIssue::ByteLimitExceeded {
            actual: value_bytes,
            maximum: input.profile.max_operation_bytes,
        }]));
    }
    let next_durable_bytes = checked_adapter_add(ByteAddition {
        base_bytes: input.durable_bytes,
        added_bytes: value_bytes,
    })?;
    let maximum = input.quota_bytes.min(input.profile.max_namespace_bytes);
    if next_durable_bytes > maximum {
        return Err(adapter_validation_error("restore", &[DurabilityIssue::NamespaceQuotaExceeded {
            actual: next_durable_bytes,
            maximum,
        }]));
    }
    debug_assert!(value_bytes <= input.profile.max_operation_bytes);
    debug_assert!(next_durable_bytes <= maximum);
    Ok((
        LogRecord {
            sequence: input.sequence,
            value: value.to_vec(),
            value_ref: value_ref.to_string(),
            durability,
        },
        next_durable_bytes,
    ))
}
