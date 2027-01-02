use super::super::*;

pub(in super::super) fn checks_value_from_pairs(checks: &[(&str, &str)]) -> IoValue {
    record("checks", vec![sequence(
        checks.iter().map(|(name, status)| record("check", vec![string(name), string(status)])).collect(),
    )])
}

pub(in super::super) fn parse_checks(value: &PreservesValue<IoValue>) -> Result<Vec<String>> {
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
            return Err(Failure::invalid_harness(format!("eval cache check {name} has status {status}")));
        }
        parsed.push(name);
    }
    Ok(parsed)
}

pub(in super::super) fn require_check(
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

pub(in super::super) fn require_schema(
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

pub(in super::super) fn simple_record<'a>(
    value: &'a IoValue,
    label: &str,
    arity: usize,
) -> Result<std::borrow::Cow<'a, Record<PreservesValue<IoValue>>>> {
    value
        .collect_simple_record(label, Some(arity))
        .ok_or_else(|| Failure::invalid_harness(format!("expected <{label} ...> with arity {arity}")))
}

pub(in super::super) fn required_sequence<'a>(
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

pub(in super::super) fn required_string(value: &PreservesValue<IoValue>, field: &str) -> Result<String> {
    value
        .as_string()
        .map(|value| value.into_owned())
        .ok_or_else(|| Failure::invalid_harness(format!("expected string for {field}")))
}

pub(in super::super) fn required_ref(value: &PreservesValue<IoValue>, field: &str) -> Result<String> {
    let value = required_string(value, field)?;
    validate_ref(&value, crate::codec::FieldLabel(field))?;
    Ok(value)
}

pub(in super::super) fn required_u64(value: &PreservesValue<IoValue>, field: &str) -> Result<u64> {
    value
        .as_u64()
        .ok_or_else(|| Failure::invalid_harness(format!("expected u64 for {field}")))?
        .map_err(|error| Failure::invalid_harness(format!("u64 out of range for {field}: {error}")))
}

pub(in super::super) fn checked_table_len(count: u64, label: &str) -> Result<usize> {
    usize::try_from(count).map_err(|_| Failure::invalid_harness(format!("{label} count {count} exceeds usize")))
}

pub(in super::super) fn push_bounded<T>(
    values: &mut impl crate::bounded::VecSink<T>,
    value: T,
    maximum: usize,
    label: &str,
) -> Result<()> {
    let total = values
        .item_count()
        .checked_add(1)
        .ok_or_else(|| Failure::invalid_harness(format!("{label} count overflow")))?;
    if total > maximum {
        return Err(Failure::invalid_harness(format!("{label} count {total} exceeds bound {maximum}")));
    }
    values.push_item(value);
    Ok(())
}

pub(in super::super) fn validate_ref(value_ref: &str, field: crate::codec::FieldLabel<'_>) -> Result<()> {
    validate_non_empty(value_ref, field)?;
    validate_content_ref(value_ref).map_err(|error| {
        Failure::invalid_harness(format!("{} must be a canonical content ref, got {value_ref}: {error}", field.0))
    })
}

pub(in super::super) struct ApplyRefMatchInput<'a> {
    pub(in super::super) root: &'a Path,
    pub(in super::super) apply_refs: &'a [String],
    pub(in super::super) subsystem: &'a str,
    pub(in super::super) action: &'a str,
    pub(in super::super) object_ref: &'a str,
    pub(in super::super) object_kind: &'a str,
    pub(in super::super) retention_class: &'a str,
}

pub(in super::super) fn matching_apply_ref<'a>(input: ApplyRefMatchInput<'a>) -> Option<&'a str> {
    let mut fallback_ref = None;
    for apply_ref in input.apply_refs {
        let Ok(apply) = crate::custody::read_gc_apply(input.root, apply_ref) else {
            if fallback_ref.is_none() {
                fallback_ref = Some(apply_ref.as_str());
            }
            continue;
        };
        let is_pass_action =
            apply.decision == "pass" && apply.subsystem == input.subsystem && apply.action == input.action;
        let is_same_object = apply.object_ref == input.object_ref
            && apply.object_kind == input.object_kind
            && apply.retention_class == input.retention_class;
        if is_pass_action && is_same_object {
            return Some(apply_ref.as_str());
        }
        if fallback_ref.is_none() {
            fallback_ref = Some(apply_ref.as_str());
        }
    }
    fallback_ref
}

pub(in super::super) fn validate_refs(refs: &[String], field: &str) -> Result<()> {
    for value_ref in refs {
        validate_ref(value_ref, crate::codec::FieldLabel(field))?;
    }
    Ok(())
}

pub(in super::super) fn validate_non_empty(value: &str, field: crate::codec::FieldLabel<'_>) -> Result<()> {
    if value.is_empty() {
        Err(Failure::invalid_harness(format!("{} cannot be empty", field.0)))
    } else {
        Ok(())
    }
}

pub(in super::super) fn index_error(error: impl std::fmt::Display) -> Failure {
    Failure::invalid_harness(format!("eval cache redb index error: {error}"))
}
