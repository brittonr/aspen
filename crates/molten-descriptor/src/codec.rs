use molten_preserves_core::bounded::Count;

use super::*;

pub(super) fn parse_ref_sequence_value(value: &Value<IoValue>, label: &str) -> Result<Vec<String>> {
    let items = required_sequence(value, label)?;
    let mut refs = Vec::with_capacity(items.len());
    for item in items.iter() {
        refs.push(required_ref(item, label)?);
    }
    Ok(refs)
}

pub(super) fn checks_value(names: &[&str]) -> IoValue {
    molten_preserves_shell::passing_checks_value(names)
}

pub(super) fn parse_checks(value: &Value<IoValue>) -> Result<Vec<String>> {
    molten_preserves_shell::parse_status_checks(value, &["pass", "fail"], None, "schema identity")
}

/// Requires check names only: this establishes record shape, not verification. Statuses, including
/// a constant `pass` on a denial label, are producer-described; admission uses the decision and
/// bound refs.
pub(super) fn require_check(checks: &[String], expected: &str, context: &str) -> Result<()> {
    molten_preserves_shell::require_check_name(checks, expected, context)
}

pub(super) fn require_schema(value: &Value<IoValue>, expected: &str, context: &str) -> Result<()> {
    molten_preserves_shell::require_schema_field(value, expected, context)
}

pub(super) fn simple_record<'a>(
    value: &'a IoValue,
    label: &str,
    arity: usize,
) -> Result<std::borrow::Cow<'a, Record<Value<IoValue>>>> {
    molten_preserves_shell::simple_record_fields(value, label, arity.to_u64("record arity")?)
}

pub(super) fn required_sequence<'a>(
    value: &'a Value<IoValue>,
    field: &str,
) -> Result<std::borrow::Cow<'a, [Value<IoValue>]>> {
    Ok(match molten_preserves_shell::required_sequence_field(value, field)? {
        std::borrow::Cow::Borrowed(items) => std::borrow::Cow::Borrowed(items.as_slice()),
        std::borrow::Cow::Owned(items) => std::borrow::Cow::Owned(items),
    })
}

pub(super) fn required_string(value: &Value<IoValue>, field: &str) -> Result<String> {
    molten_preserves_shell::required_string_field(value, field)
}

pub(super) fn required_ref(value: &Value<IoValue>, field: &str) -> Result<String> {
    let value = required_string(value, field)?;
    validate_ref(&value, field)?;
    Ok(value)
}

pub(super) fn push_bounded<T>(
    values: &mut impl molten_preserves_core::bounded::VecSink<T>,
    value: T,
    maximum: usize,
    label: &str,
) -> Result<()> {
    Ok(molten_preserves_core::bounded::push(values, value, maximum, label)?)
}

pub(super) fn validate_ref(value_ref: &str, field: &str) -> Result<()> {
    validate_non_empty(value_ref, field)?;
    validate_content_ref(value_ref).map_err(|error| {
        MoltenError::invalid_harness(format!("{field} must be a canonical content ref, got {value_ref}: {error}"))
    })
}

pub(super) fn validate_refs(refs: &[String], field: &str) -> Result<()> {
    refs.iter().try_for_each(|value_ref| validate_ref(value_ref, field))
}

pub(super) fn validate_non_empty(value: &str, field: &str) -> Result<()> {
    molten_preserves_shell::validate_non_empty(value, field)
}
