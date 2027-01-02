use super::*;

pub(super) fn parse_effect(
    value: &preserves::Value<preserves::IOValue>,
    maximum_value_bytes: u64,
) -> crate::failures::Result<MaterializedEffectRequest> {
    let value = crate::codec::value_to_iovalue(value);
    let fields = crate::codec::simple_record_fields(&value, EFFECT_RECORD, EFFECT_FIELD_COUNT)?;
    let target_value = crate::codec::value_to_iovalue(&fields[0]);
    let target_fields = crate::codec::simple_record_fields(&target_value, PORT_TARGET_RECORD, PORT_TARGET_FIELD_COUNT)
        .map_err(|_| {
            crate::failures::Failure::invalid_harness("native callback effect target must be an exact fabric port")
        })?;
    let schema = crate::codec::required_string_field(&fields[8], "effect schema")?;
    if schema != NATIVE_CALLBACK_OUTCOME_SCHEMA {
        return Err(crate::failures::Failure::invalid_harness("native callback effect schema mismatch"));
    }
    let request = parse_value(&fields[4], "effect request", maximum_value_bytes)?;
    debug_assert_eq!(schema, NATIVE_CALLBACK_OUTCOME_SCHEMA);
    debug_assert!(!request.value_ref.is_empty());
    Ok(MaterializedEffectRequest {
        effect: TypedEffectRequest {
            target: EffectTarget::FabricPort(crate::fabric::FabricPortKey {
                port_id: crate::codec::required_string_field(&target_fields[0], "effect port id")?,
                version: crate::codec::required_string_field(&target_fields[1], "effect port version")?,
            }),
            operation: crate::codec::required_string_field(&fields[1], "effect operation")?,
            input_schema_ref: crate::codec::required_string_field(&fields[2], "effect input schema")?,
            output_schema_ref: crate::codec::required_string_field(&fields[3], "effect output schema")?,
            request_ref: request.value_ref.clone(),
            generation: crate::system_extension::Generation::new(required_u64(&fields[5], "effect generation")?),
            incarnation: crate::system_extension::Incarnation::new(required_u64(&fields[6], "effect incarnation")?),
            accounted_bytes: required_u64(&fields[7], "effect accounted bytes")?,
        },
        request,
    })
}

pub(super) fn optional_value(value: Option<&GuestCallbackValue>) -> preserves::IOValue {
    value.map_or_else(
        || crate::codec::record(NONE_RECORD, Vec::new()),
        |value| crate::codec::record(SOME_RECORD, vec![value_value(value)]),
    )
}

pub(super) fn parse_optional_value(
    value: &preserves::Value<preserves::IOValue>,
    field: &str,
    maximum_value_bytes: u64,
) -> crate::failures::Result<Option<GuestCallbackValue>> {
    let value = crate::codec::value_to_iovalue(value);
    if value.collect_simple_record(NONE_RECORD, Some(0)).is_some() {
        return Ok(None);
    }
    let fields = crate::codec::simple_record_fields(&value, SOME_RECORD, 1)?;
    parse_value(&fields[0], field, maximum_value_bytes).map(Some)
}

pub(super) fn value_value(value: &GuestCallbackValue) -> preserves::IOValue {
    crate::codec::record(VALUE_RECORD, vec![crate::codec::string(&value.value_ref), bytes_value(&value.bytes)])
}

pub(super) fn parse_value(
    value: &preserves::Value<preserves::IOValue>,
    field: &str,
    maximum_bytes: u64,
) -> crate::failures::Result<GuestCallbackValue> {
    let value = crate::codec::value_to_iovalue(value);
    let fields = crate::codec::simple_record_fields(&value, VALUE_RECORD, VALUE_FIELD_COUNT)?;
    let value = GuestCallbackValue {
        value_ref: crate::codec::required_content_ref_string(&fields[0], field)?,
        bytes: parse_bytes(&fields[1], field, maximum_bytes)?,
    };
    super::admit_callback_value(&value, maximum_bytes).map_err(value_error)?;
    Ok(value)
}

fn bytes_value(bytes: &[u8]) -> preserves::IOValue {
    crate::codec::sequence(bytes.iter().map(|byte| crate::codec::u64_value(u64::from(*byte))).collect())
}

fn parse_bytes(
    value: &preserves::Value<preserves::IOValue>,
    field: &str,
    maximum_bytes: u64,
) -> crate::failures::Result<Vec<u8>> {
    let values = crate::codec::required_sequence_field(value, field)?;
    require_byte_bound_len(values.len(), maximum_bytes, field)?;
    values
        .iter()
        .map(|value| {
            let number = required_u64(value, field)?;
            u8::try_from(number).map_err(|_| {
                crate::failures::Failure::invalid_harness(format!("{field} contains a value outside the byte range"))
            })
        })
        .collect()
}

pub(super) fn require_input_links(
    context: &CallbackContext,
    invocation: &CallbackInvocation,
    inputs: &CallbackInputs,
) -> crate::failures::Result<()> {
    if invocation.payload_ref.as_deref() != inputs.payload.as_ref().map(|value| value.value_ref.as_str()) {
        return Err(crate::failures::Failure::invalid_harness("native callback payload reference lacks exact bytes"));
    }
    if context.state_ref.as_deref() != inputs.state.as_ref().map(|value| value.value_ref.as_str()) {
        return Err(crate::failures::Failure::invalid_harness("native callback state reference lacks exact bytes"));
    }
    for value in inputs.payload.iter().chain(inputs.state.iter()) {
        super::admit_callback_value(value, u64::MAX).map_err(value_error)?;
    }
    Ok(())
}

pub(super) fn ref_sequence(references: &[String]) -> preserves::IOValue {
    crate::codec::sequence(references.iter().map(crate::codec::string).collect())
}

pub(super) fn parse_ref_sequence(
    value: &preserves::Value<preserves::IOValue>,
    field: &str,
    maximum: u64,
) -> crate::failures::Result<Vec<String>> {
    let values = crate::codec::required_sequence_field(value, field)?;
    require_item_bound(values.len(), maximum, field)?;
    values.iter().map(|value| crate::codec::required_content_ref_string(value, field)).collect()
}

pub(super) fn required_u64(value: &preserves::Value<preserves::IOValue>, field: &str) -> crate::failures::Result<u64> {
    value
        .as_u64()
        .ok_or_else(|| crate::failures::Failure::invalid_harness(format!("expected u64 for {field}")))?
        .map_err(|error| crate::failures::Failure::invalid_harness(format!("u64 out of range for {field}: {error}")))
}

pub(super) fn parse_health(value: &str) -> crate::failures::Result<HealthState> {
    match value {
        "unknown" => Ok(HealthState::Unknown),
        "starting" => Ok(HealthState::Starting),
        "healthy" => Ok(HealthState::Healthy),
        "degraded" => Ok(HealthState::Degraded),
        "failed" => Ok(HealthState::Failed),
        "quarantined" => Ok(HealthState::Quarantined),
        "stopped" => Ok(HealthState::Stopped),
        _ => Err(crate::failures::Failure::invalid_harness("native callback health is unsupported")),
    }
}

pub(super) fn require_byte_bound(bytes: &[u8], maximum: u64, label: &str) -> crate::failures::Result<()> {
    require_byte_bound_len(bytes.len(), maximum, label)
}

fn require_byte_bound_len(actual: usize, maximum: u64, label: &str) -> crate::failures::Result<()> {
    let actual = u64::try_from(actual)
        .map_err(|_| crate::failures::Failure::invalid_harness(format!("{label} length does not fit u64")))?;
    if actual > maximum {
        return Err(crate::failures::Failure::invalid_harness(format!("{label} exceeds {maximum} bytes")));
    }
    Ok(())
}

pub(super) fn require_item_bound(actual: usize, maximum: u64, label: &str) -> crate::failures::Result<()> {
    let actual = u64::try_from(actual)
        .map_err(|_| crate::failures::Failure::invalid_harness(format!("{label} count does not fit u64")))?;
    if actual > maximum {
        return Err(crate::failures::Failure::invalid_harness(format!("{label} exceeds its item bound")));
    }
    Ok(())
}

pub(super) fn value_error(error: super::ValuePortFailure) -> crate::failures::Failure {
    crate::failures::Failure::invalid_harness(error.message)
}
