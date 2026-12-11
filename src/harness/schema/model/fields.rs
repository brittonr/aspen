use preserves::ValueImpl;

pub(in super::super) fn sequence_strings(
    value: &preserves::Value<preserves::IOValue>,
    field: &str,
) -> crate::failures::Result<Vec<String>> {
    let values = required_sequence(value, field)?;
    values.iter().map(|value| required_string(&value, field)).collect()
}

pub(in super::super) fn required_record_iovalue(
    value: &preserves::Value<preserves::IOValue>,
    label: &str,
    _field: &str,
) -> crate::failures::Result<preserves::IOValue> {
    let value = crate::codec::value_to_iovalue(value);
    let record = simple_record(&value, label, 1)?;
    Ok(crate::codec::value_to_iovalue(&record[0]))
}

pub(in super::super) fn required_record_string(
    value: &preserves::Value<preserves::IOValue>,
    label: &str,
    field: &str,
) -> crate::failures::Result<String> {
    let value = crate::codec::value_to_iovalue(value);
    let record = simple_record(&value, label, 1)?;
    required_string(&record[0], field)
}

pub(in super::super) fn required_record_hash(
    value: &preserves::Value<preserves::IOValue>,
    label: &str,
    field: &str,
) -> crate::failures::Result<String> {
    let value = crate::codec::value_to_iovalue(value);
    let record = simple_record(&value, label, 1)?;
    required_hash(&record[0], field)
}

pub(in super::super) fn required_record_bool(
    value: &preserves::Value<preserves::IOValue>,
    label: &str,
    field: &str,
) -> crate::failures::Result<bool> {
    let value = crate::codec::value_to_iovalue(value);
    let record = simple_record(&value, label, 1)?;
    required_bool(&record[0], field)
}

pub(in super::super) fn required_record_u64(
    value: &preserves::Value<preserves::IOValue>,
    label: &str,
    field: &str,
) -> crate::failures::Result<u64> {
    let value = crate::codec::value_to_iovalue(value);
    let record = simple_record(&value, label, 1)?;
    required_u64(&record[0], field)
}

pub(in super::super) fn required_record_sequence(
    value: &preserves::Value<preserves::IOValue>,
    label: &str,
    field: &str,
) -> crate::failures::Result<Vec<preserves::Value<preserves::IOValue>>> {
    let value = crate::codec::value_to_iovalue(value);
    let record = simple_record(&value, label, 1)?;
    let owned = crate::codec::value_to_iovalue(&record[0]);
    Ok(owned
        .collect_sequence()
        .ok_or_else(|| crate::failures::Failure::invalid_harness(format!("expected sequence for {field}")))?
        .into_owned())
}

pub(in super::super) fn required_record_hash_sequence(
    value: &preserves::Value<preserves::IOValue>,
    label: &str,
    field: &str,
) -> crate::failures::Result<Vec<String>> {
    let value = crate::codec::value_to_iovalue(value);
    let record = simple_record(&value, label, 1)?;
    let values = required_sequence(&record[0], field)?;
    values.iter().map(|value| required_hash(&value, field)).collect()
}

pub(in super::super) fn required_record_string_sequence(
    value: &preserves::Value<preserves::IOValue>,
    label: &str,
    field: &str,
) -> crate::failures::Result<Vec<String>> {
    let value = crate::codec::value_to_iovalue(value);
    let record = simple_record(&value, label, 1)?;
    let values = required_sequence(&record[0], field)?;
    values.iter().map(|value| required_string(&value, field)).collect()
}

pub(in super::super) fn required_record_iovalue_sequence(
    value: &preserves::Value<preserves::IOValue>,
    label: &str,
    field: &str,
) -> crate::failures::Result<Vec<preserves::IOValue>> {
    let value = crate::codec::value_to_iovalue(value);
    let record = simple_record(&value, label, 1)?;
    let values = required_sequence(&record[0], field)?;
    Ok(values.iter().map(|value| crate::codec::value_to_iovalue(&value)).collect())
}

pub(in super::super) fn simple_record<'a>(
    value: &'a preserves::IOValue,
    label: &str,
    arity: usize,
) -> crate::failures::Result<std::borrow::Cow<'a, preserves::Record<preserves::Value<preserves::IOValue>>>> {
    value
        .collect_simple_record(label, Some(arity))
        .ok_or_else(|| crate::failures::Failure::invalid_harness(format!("expected <{label} ...> with arity {arity}")))
}

pub(in super::super) fn value_has_record_label(value: &preserves::Value<preserves::IOValue>, label: &str) -> bool {
    value.collect_simple_record(label, None).is_some()
}

#[allow(clippy::owned_cow)]
pub(in super::super) fn required_sequence<'a>(
    value: &'a preserves::Value<preserves::IOValue>,
    field: &str,
) -> crate::failures::Result<std::borrow::Cow<'a, Vec<preserves::Value<preserves::IOValue>>>> {
    value
        .collect_sequence()
        .ok_or_else(|| crate::failures::Failure::invalid_harness(format!("expected sequence for {field}")))
}

pub(in super::super) fn required_string(
    value: &preserves::Value<preserves::IOValue>,
    field: &str,
) -> crate::failures::Result<String> {
    value
        .as_string()
        .map(|value| value.into_owned())
        .ok_or_else(|| crate::failures::Failure::invalid_harness(format!("expected string for {field}")))
}

fn required_bool(value: &preserves::Value<preserves::IOValue>, field: &str) -> crate::failures::Result<bool> {
    value
        .as_boolean()
        .ok_or_else(|| crate::failures::Failure::invalid_harness(format!("expected boolean for {field}")))
}

pub(in super::super) fn optional_string(
    value: &preserves::Value<preserves::IOValue>,
    field: &str,
) -> crate::failures::Result<Option<String>> {
    if value.as_boolean() == Some(false) {
        Ok(None)
    } else {
        required_string(value, field).map(Some)
    }
}

pub(in super::super) fn optional_request_string(
    value: &preserves::Value<preserves::IOValue>,
    field: &str,
) -> crate::failures::Result<Option<String>> {
    if value.as_boolean() == Some(false) || value.collect_simple_record("none", Some(0)).is_some() {
        return Ok(None);
    }
    if let Some(some) = value.collect_simple_record("some", Some(1)) {
        return required_string(&some[0], field).map(Some);
    }
    // Compatibility with early reports that encoded present optional strings directly.
    required_string(value, field).map(Some)
}

pub(in super::super) fn optional_request_runtime_value(
    value: &preserves::Value<preserves::IOValue>,
    _field: &str,
) -> crate::failures::Result<Option<crate::testbed::nucleus::RuntimeValue>> {
    if value.as_boolean() == Some(false) || value.collect_simple_record("none", Some(0)).is_some() {
        return Ok(None);
    }
    if let Some(some) = value.collect_simple_record("some", Some(1)) {
        return crate::engine::runtime_value(&crate::codec::value_to_iovalue(&some[0])).map(Some);
    }
    // Compatibility with early reports that encoded present optional values directly.
    crate::engine::runtime_value(&crate::codec::value_to_iovalue(value)).map(Some)
}

pub(in super::super) fn optional_request_u64(
    value: &preserves::Value<preserves::IOValue>,
    field: &str,
) -> crate::failures::Result<Option<u64>> {
    if value.as_boolean() == Some(false) || value.collect_simple_record("none", Some(0)).is_some() {
        return Ok(None);
    }
    if let Some(some) = value.collect_simple_record("some", Some(1)) {
        return required_u64(&some[0], field).map(Some);
    }
    // Compatibility with early reports that encoded present optional integers directly.
    required_u64(value, field).map(Some)
}

pub(in super::super) fn optional_action(
    value: &preserves::Value<preserves::IOValue>,
    field: &str,
) -> crate::failures::Result<Option<crate::engine::AdmissionAction>> {
    if value.as_boolean() == Some(false) {
        Ok(None)
    } else {
        super::super::roster::parse_admission_action(&required_string(value, field)?).map(Some)
    }
}

pub(in super::super) fn optional_runtime_match_value(
    value: &preserves::Value<preserves::IOValue>,
) -> crate::failures::Result<Option<crate::testbed::nucleus::RuntimeValue>> {
    if value.as_boolean() == Some(false) {
        Ok(None)
    } else {
        crate::engine::runtime_value(&crate::codec::value_to_iovalue(value)).map(Some)
    }
}

pub(in super::super) fn required_hash(
    value: &preserves::Value<preserves::IOValue>,
    field: &str,
) -> crate::failures::Result<String> {
    let hash = required_string(value, field)?;
    crate::codec::validate_content_ref(&hash).map_err(|error| {
        crate::failures::Failure::invalid_harness(format!(
            "expected canonical content ref for {field}, got {hash}: {error}"
        ))
    })?;
    Ok(hash)
}

pub(in super::super) fn required_runtime_value(
    value: &preserves::Value<preserves::IOValue>,
    _field: &str,
) -> crate::failures::Result<crate::testbed::nucleus::RuntimeValue> {
    crate::engine::runtime_value(&crate::codec::value_to_iovalue(value))
}

pub(in super::super) fn required_u64(
    value: &preserves::Value<preserves::IOValue>,
    field: &str,
) -> crate::failures::Result<u64> {
    value
        .as_u64()
        .ok_or_else(|| crate::failures::Failure::invalid_harness(format!("expected u64 for {field}")))?
        .map_err(|error| crate::failures::Failure::invalid_harness(format!("u64 out of range for {field}: {error}")))
}
