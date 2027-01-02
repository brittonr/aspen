use super::super::*;

pub(in crate::narratives) fn optional_string_value(value: Option<&str>) -> IoValue {
    value.map_or_else(|| record("none", Vec::new()), |value| record("some", vec![string(value)]))
}

pub(in crate::narratives) fn optional_u64_value(value: Option<u64>) -> IoValue {
    value.map_or_else(|| record("none", Vec::new()), |value| record("some", vec![u64_value(value)]))
}

pub(in crate::narratives) fn parse_optional_ref_value(value: &PreservesValue<IoValue>) -> Result<Option<String>> {
    if value.collect_simple_record("none", Some(0)).is_some() {
        return Ok(None);
    }
    if let Some(fields) = value.collect_simple_record("some", Some(1)) {
        return required_ref(&fields[0], "optional ref").map(Some);
    }
    required_ref(value, "optional ref").map(Some)
}

pub(in crate::narratives) fn parse_optional_string_value(value: &PreservesValue<IoValue>) -> Result<Option<String>> {
    if value.collect_simple_record("none", Some(0)).is_some() {
        return Ok(None);
    }
    if let Some(fields) = value.collect_simple_record("some", Some(1)) {
        return required_string(&fields[0], "optional string").map(Some);
    }
    required_string(value, "optional string").map(Some)
}

pub(in crate::narratives) fn parse_optional_u64_value(value: &PreservesValue<IoValue>) -> Result<Option<u64>> {
    if value.collect_simple_record("none", Some(0)).is_some() {
        return Ok(None);
    }
    if let Some(fields) = value.collect_simple_record("some", Some(1)) {
        return required_u64(&fields[0], "optional u64").map(Some);
    }
    required_u64(value, "optional u64").map(Some)
}

pub(in crate::narratives) fn record_string(value: &PreservesValue<IoValue>, label: &str) -> Result<String> {
    let value = value_to_iovalue(value);
    let record = simple_record(&value, label, 1)?;
    required_string(&record[0], label)
}

pub(in crate::narratives) fn record_u64(value: &PreservesValue<IoValue>, label: &str) -> Result<u64> {
    let value = value_to_iovalue(value);
    let record = simple_record(&value, label, 1)?;
    required_u64(&record[0], label)
}

pub(in crate::narratives) fn record_ref(value: &PreservesValue<IoValue>, label: &str) -> Result<String> {
    let value = value_to_iovalue(value);
    let record = simple_record(&value, label, 1)?;
    required_ref(&record[0], label)
}

pub(in crate::narratives) fn record_optional_ref(
    value: &PreservesValue<IoValue>,
    label: &str,
) -> Result<Option<String>> {
    let value = value_to_iovalue(value);
    let record = simple_record(&value, label, 1)?;
    parse_optional_ref_value(&record[0])
}

pub(in crate::narratives) fn record_optional_u64(value: &PreservesValue<IoValue>, label: &str) -> Result<Option<u64>> {
    let value = value_to_iovalue(value);
    let record = simple_record(&value, label, 1)?;
    parse_optional_u64_value(&record[0])
}

pub(in crate::narratives) fn record_ref_sequence(value: &PreservesValue<IoValue>, label: &str) -> Result<Vec<String>> {
    let value = value_to_iovalue(value);
    let record = simple_record(&value, label, 1)?;
    parse_ref_sequence_value(&record[0], label)
}

pub(in crate::narratives) fn record_sequence(
    value: &PreservesValue<IoValue>,
    label: &str,
) -> Result<Vec<PreservesValue<IoValue>>> {
    let value = value_to_iovalue(value);
    let record = simple_record(&value, label, 1)?;
    Ok(required_sequence(&record[0], label)?.iter().cloned().collect())
}

pub(in crate::narratives) fn record_modifier_sequence(
    value: &PreservesValue<IoValue>,
) -> Result<Vec<TranscriptModifier>> {
    let value = value_to_iovalue(value);
    let record = simple_record(&value, "modifiers", 1)?;
    let items = required_sequence(&record[0], "modifiers")?;
    ensure_count_at_most(
        crate::bounded::CountBound {
            count: items.len(),
            maximum: MAX_TRANSCRIPT_SEQUENCE_ITEMS,
        },
        "transcript modifiers",
    )?;
    let mut modifiers = Vec::with_capacity(items.len());
    for item in items.iter() {
        let item = value_to_iovalue(item);
        let fields = simple_record(&item, "modifier", 2)?;
        let name = required_string(&fields[0], "modifier name")?;
        validate_modifier(&name)?;
        push_bounded(
            &mut modifiers,
            TranscriptModifier {
                name,
                value: parse_optional_string_value(&fields[1])?,
            },
            MAX_TRANSCRIPT_SEQUENCE_ITEMS,
            "transcript modifiers",
        )?;
    }
    debug_assert_eq!(modifiers.len(), items.len());
    debug_assert!(modifiers.len() <= MAX_TRANSCRIPT_SEQUENCE_ITEMS);
    Ok(modifiers)
}

pub(in crate::narratives) fn parse_ref_sequence_value(
    value: &PreservesValue<IoValue>,
    label: &str,
) -> Result<Vec<String>> {
    let items = required_sequence(value, label)?;
    let mut refs = Vec::with_capacity(items.len());
    for item in items.iter() {
        refs.push(required_ref(item, label)?);
    }
    Ok(refs)
}

pub(in crate::narratives) fn refs_sequence(refs: &[String]) -> IoValue {
    sequence(refs.iter().map(string).collect())
}

pub(in crate::narratives) fn sorted_unique(refs: &[String]) -> Vec<String> {
    refs.iter().cloned().collect::<Set<_>>().into_iter().collect()
}

pub(in crate::narratives) fn checks_value(names: &[&str]) -> IoValue {
    checks_value_from_pairs(&names.iter().map(|name| (*name, "pass")).collect::<Vec<_>>())
}

pub(in crate::narratives) fn checks_value_from_pairs(checks: &[(&str, &str)]) -> IoValue {
    record("checks", vec![sequence(
        checks.iter().map(|(name, status)| record("check", vec![string(name), string(status)])).collect(),
    )])
}

pub(in crate::narratives) fn parse_checks(value: &PreservesValue<IoValue>) -> Result<Vec<String>> {
    let value = value_to_iovalue(value);
    let checks = simple_record(&value, "checks", 1)?;
    let items = required_sequence(&checks[0], "checks")?;
    let mut parsed = Vec::with_capacity(items.len());
    for item in items.iter() {
        let item = value_to_iovalue(item);
        let check = simple_record(&item, "check", 2)?;
        let name = required_string(&check[0], "check name")?;
        let status = required_string(&check[1], "check status")?;
        if status != "pass" && status != "fail" {
            return Err(Failure::invalid_harness(format!("transcript check {name} has status {status}")));
        }
        parsed.push(name);
    }
    Ok(parsed)
}

pub(in crate::narratives) fn require_check(
    checks: &[String],
    expected: &str,
    context: crate::codec::FieldLabel<'_>,
) -> Result<()> {
    if checks.iter().any(|check| check == expected) {
        Ok(())
    } else {
        Err(Failure::invalid_harness(format!("{} missing {expected} check", context.0)))
    }
}

pub(in crate::narratives) fn require_schema(
    value: &PreservesValue<IoValue>,
    expected: &str,
    context: crate::codec::FieldLabel<'_>,
) -> Result<()> {
    let actual = required_string(value, context.0)?;
    if actual == expected {
        Ok(())
    } else {
        Err(Failure::invalid_harness(format!("unsupported {} schema {actual}; expected {expected}", context.0)))
    }
}

pub(in crate::narratives) fn simple_record<'a>(
    value: &'a IoValue,
    label: &str,
    arity: usize,
) -> Result<std::borrow::Cow<'a, PreservesRecord<PreservesValue<IoValue>>>> {
    value
        .collect_simple_record(label, Some(arity))
        .ok_or_else(|| Failure::invalid_harness(format!("expected <{label} ...> with arity {arity}")))
}

pub(in crate::narratives) fn required_sequence<'a>(
    value: &'a PreservesValue<IoValue>,
    field: &str,
) -> Result<std::borrow::Cow<'a, [PreservesValue<IoValue>]>> {
    match value
        .collect_sequence()
        .ok_or_else(|| Failure::invalid_harness(format!("expected sequence for {field}")))?
    {
        std::borrow::Cow::Borrowed(items) => Ok(std::borrow::Cow::Borrowed(items.as_slice())),
        std::borrow::Cow::Owned(items) => Ok(std::borrow::Cow::Owned(items)),
    }
}

pub(in crate::narratives) fn required_string(value: &PreservesValue<IoValue>, field: &str) -> Result<String> {
    value
        .as_string()
        .map(|value| value.into_owned())
        .ok_or_else(|| Failure::invalid_harness(format!("expected string for {field}")))
}

pub(in crate::narratives) fn required_ref(value: &PreservesValue<IoValue>, field: &str) -> Result<String> {
    let value = required_string(value, field)?;
    validate_ref(&value, crate::codec::FieldLabel(field))?;
    Ok(value)
}

pub(in crate::narratives) fn required_u64(value: &PreservesValue<IoValue>, field: &str) -> Result<u64> {
    value
        .as_u64()
        .ok_or_else(|| Failure::invalid_harness(format!("expected u64 for {field}")))?
        .map_err(|error| Failure::invalid_harness(format!("u64 out of range for {field}: {error}")))
}
