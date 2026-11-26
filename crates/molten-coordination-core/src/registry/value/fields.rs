//! Field readers over registry records, rendering the pre-extraction parser denials.
//!
//! A record field is `<label value>`; sequences, refs, optional refs and checks nest inside one.

/// The fields of `<label ...>` with exactly `arity` fields.
pub(crate) fn record_fields<'a>(
    value: &'a molten_preserves_core::model::PackedValue,
    label: &'static str,
    arity: u64,
) -> super::error::Result<&'a [molten_preserves_core::model::PackedValue]> {
    value.symbol_record_fields(label, arity).ok_or(super::error::RegistryError::RecordShape { label })
}

/// The fields of `<label ...>`, denied with the fixed `message` when the shape differs.
pub(crate) fn record_fields_or<'a>(
    value: &'a molten_preserves_core::model::PackedValue,
    label: &str,
    arity: u64,
    message: &'static str,
) -> super::error::Result<&'a [molten_preserves_core::model::PackedValue]> {
    value.symbol_record_fields(label, arity).ok_or(super::error::RegistryError::Denied(message))
}

fn single_field<'a>(
    value: &'a molten_preserves_core::model::PackedValue,
    label: &'static str,
) -> super::error::Result<&'a molten_preserves_core::model::PackedValue> {
    let [field] = record_fields(value, label, 1)? else {
        return Err(super::error::RegistryError::RecordShape { label });
    };
    Ok(field)
}

pub(crate) fn record_string(
    value: &molten_preserves_core::model::PackedValue,
    label: &'static str,
) -> super::error::Result<String> {
    required_string(single_field(value, label)?, label)
}

pub(crate) fn record_ref(
    value: &molten_preserves_core::model::PackedValue,
    label: &'static str,
) -> super::error::Result<String> {
    let reference = record_string(value, label)?;
    super::validate::require_ref(&reference, label)?;
    Ok(reference)
}

pub(crate) fn record_optional_ref(
    value: &molten_preserves_core::model::PackedValue,
    label: &'static str,
) -> super::error::Result<Option<String>> {
    parse_optional_ref_value(single_field(value, label)?)
}

/// The value inside `<label value>`.
pub(crate) fn record_value(
    value: &molten_preserves_core::model::PackedValue,
    label: &'static str,
) -> super::error::Result<molten_preserves_core::model::PackedValue> {
    single_field(value, label).cloned()
}

pub(crate) fn record_u64(
    value: &molten_preserves_core::model::PackedValue,
    label: &'static str,
) -> super::error::Result<u64> {
    required_u64(single_field(value, label)?, label)
}

pub(crate) fn record_bool(
    value: &molten_preserves_core::model::PackedValue,
    label: &'static str,
) -> super::error::Result<bool> {
    match single_field(value, label)? {
        molten_preserves_core::model::PackedValue::Boolean(flag) => Ok(*flag),
        _ => Err(super::error::RegistryError::ExpectedBool { field: label }),
    }
}

/// `<none>`, `<some "blake3:...">`, or a bare ref string.
pub(crate) fn parse_optional_ref_value(
    value: &molten_preserves_core::model::PackedValue,
) -> super::error::Result<Option<String>> {
    const FIELD: &str = "optional raft ref";
    if value.symbol_record_fields("none", 0).is_some() {
        return Ok(None);
    }
    if let Some([inner]) = value.symbol_record_fields("some", 1) {
        return required_ref(inner, FIELD).map(Some);
    }
    required_ref(value, FIELD).map(Some)
}

pub(crate) fn parse_ref_sequence(
    value: &molten_preserves_core::model::PackedValue,
    label: &'static str,
) -> super::error::Result<Vec<String>> {
    let values = field_sequence(value, label)?;
    super::validate::ensure_count_at_most(values.len(), super::MAX_RAFT_REFS, label)?;
    values.iter().map(|item| required_ref(item, label)).collect()
}

pub(crate) fn parse_string_sequence(
    value: &molten_preserves_core::model::PackedValue,
    label: &'static str,
) -> super::error::Result<Vec<String>> {
    let values = field_sequence(value, label)?;
    super::validate::ensure_count_at_most(values.len(), super::MAX_RAFT_REFS, label)?;
    values.iter().map(|item| required_string(item, label)).collect()
}

/// The items of `<label [...]>`.
pub(crate) fn field_sequence<'a>(
    value: &'a molten_preserves_core::model::PackedValue,
    label: &'static str,
) -> super::error::Result<&'a [molten_preserves_core::model::PackedValue]> {
    match single_field(value, label)? {
        molten_preserves_core::model::PackedValue::Sequence(items) => Ok(items),
        _ => Err(super::error::RegistryError::ExpectedSequence { field: label }),
    }
}

/// The `(name, status)` pairs of `<checks [<check name status> ...]>`.
pub(crate) fn parse_checks(
    value: &molten_preserves_core::model::PackedValue,
) -> super::error::Result<Vec<(String, String)>> {
    let values = field_sequence(value, "checks")?;
    super::validate::ensure_count_at_most(values.len(), super::MAX_RAFT_COMMANDS, "raft checks")?;
    values.iter().map(parse_check).collect()
}

fn parse_check(check: &molten_preserves_core::model::PackedValue) -> super::error::Result<(String, String)> {
    let [name, status] = record_fields_or(check, "check", 2, "expected raft check")? else {
        return Err(super::error::RegistryError::Denied("expected raft check"));
    };
    Ok((required_string(name, "check name")?, required_string(status, "check status")?))
}

pub(crate) fn require_check(
    checks: &[(String, String)],
    name: &'static str,
    context: &'static str,
) -> super::error::Result<()> {
    if checks.iter().any(|(check, status)| check == name && status == "pass") {
        return Ok(());
    }
    Err(super::error::RegistryError::MissingCheck { context, name })
}

pub(crate) fn require_schema(
    value: &molten_preserves_core::model::PackedValue,
    expected: &'static str,
    field: &'static str,
) -> super::error::Result<()> {
    let actual = required_string(value, field)?;
    if actual == expected {
        return Ok(());
    }
    Err(super::error::RegistryError::SchemaMismatch {
        field,
        expected,
        actual,
    })
}

pub(crate) fn required_ref(
    value: &molten_preserves_core::model::PackedValue,
    field: &'static str,
) -> super::error::Result<String> {
    let reference = required_string(value, field)?;
    super::validate::require_ref(&reference, field)?;
    Ok(reference)
}

pub(crate) fn required_string(
    value: &molten_preserves_core::model::PackedValue,
    field: &'static str,
) -> super::error::Result<String> {
    value.as_str().map(str::to_owned).ok_or(super::error::RegistryError::ExpectedString { field })
}

pub(crate) fn required_u64(
    value: &molten_preserves_core::model::PackedValue,
    field: &'static str,
) -> super::error::Result<u64> {
    crate::packed::as_u64(value)
        .ok_or(super::error::RegistryError::ExpectedU64 { field })?
        .map_err(|issue| super::error::RegistryError::U64OutOfRange { field, issue })
}
