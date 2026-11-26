//! Canonical builders and readers shared by every protocol record.
//!
//! The builders produce exactly the values the shell's `IOValue` builders produced, so canonical
//! bytes and `blake3:` identities are unchanged; the readers refuse with the shell's diagnostics.

type Value = molten_preserves_core::model::PackedValue;
type ProtocolError = crate::denial::ProtocolError;
type Result<T, E = ProtocolError> = crate::denial::Result<T, E>;

const MAX_PROTOCOL_ITEMS: usize = crate::rules::MAX_PROTOCOL_ITEMS;

pub(crate) fn record(label: &str, fields: Vec<Value>) -> Value {
    molten_preserves_core::build::record(label, fields)
}

pub(crate) fn string(value: &str) -> Value {
    molten_preserves_core::build::string(value)
}

pub(crate) fn sequence(values: Vec<Value>) -> Value {
    molten_preserves_core::build::sequence(values)
}

pub(crate) fn u64_value(value: u64) -> Value {
    molten_preserves_core::build::u64_value(value)
}

/// The `blake3:` identity of `value`'s canonical packed bytes.
pub fn canonical_hash(value: &Value) -> String {
    molten_preserves_core::build::canonical_hash(value)
}

pub(crate) fn strings_sequence(values: &[String]) -> Value {
    molten_preserves_core::build::refs_sequence(values)
}

pub(crate) fn refs_sequence(values: &[String]) -> Value {
    molten_preserves_core::build::refs_sequence(values)
}

/// `<checks [<check name "pass"> ...]>`.
pub(crate) fn checks_value(names: &[&str]) -> Value {
    let checks = names.iter().map(|name| (*name, "pass")).collect::<Vec<_>>();
    molten_preserves_core::build::checks_value(&checks)
}

pub(crate) fn optional_ref_value(reference: Option<&str>) -> Value {
    molten_preserves_core::build::optional_ref_value(reference)
}

/// The fields of `<label ...>` with exactly `arity` fields, or `expected` as the refusal.
pub(crate) fn simple_record<'a>(value: &'a Value, label: &str, arity: u64, expected: &str) -> Result<&'a [Value]> {
    value.symbol_record_fields(label, arity).ok_or_else(|| ProtocolError::artifact(expected))
}

pub(crate) fn is_record(value: &Value, label: &str, arity: u64) -> bool {
    value.symbol_record_fields(label, arity).is_some()
}

pub(crate) fn as_sequence(value: &Value) -> Option<&[Value]> {
    match value {
        Value::Sequence(values) => Some(values),
        _ => None,
    }
}

/// The bounded sequence inside `<label [...]>`.
pub(crate) fn field_sequence<'a>(value: &'a Value, label: &str) -> Result<&'a [Value]> {
    let fields = simple_record(value, label, 1, &format!("expected <{label} [...]>"))?;
    let values =
        as_sequence(&fields[0]).ok_or_else(|| ProtocolError::artifact(format!("expected sequence for {label}")))?;
    crate::rules::ensure_count_at_most(values.len(), MAX_PROTOCOL_ITEMS, label)?;
    Ok(values)
}

pub(crate) fn parse_string_sequence(value: &Value, label: &str) -> Result<Vec<String>> {
    field_sequence(value, label)?.iter().map(|item| required_string(item, label)).collect()
}

pub(crate) fn parse_ref_sequence(value: &Value, label: &str) -> Result<Vec<String>> {
    field_sequence(value, label)?.iter().map(|item| required_ref(item, label)).collect()
}

pub(crate) fn parse_checks(value: &Value) -> Result<Vec<(String, String)>> {
    let values = field_sequence(value, "checks")?;
    let mut checks = Vec::with_capacity(values.len());
    for check in values {
        let fields = simple_record(check, "check", 2, "expected protocol check")?;
        checks.push((required_string(&fields[0], "check name")?, required_string(&fields[1], "check status")?));
    }
    Ok(checks)
}

pub(crate) fn require_check(checks: &[(String, String)], name: &str, label: &str) -> Result<()> {
    if checks.iter().any(|(check, status)| check == name && status == "pass") {
        return Ok(());
    }
    Err(ProtocolError::artifact(format!("missing passing check {name} for {label}")))
}

/// The single field of `<label VALUE>`.
pub(crate) fn record_value(value: &Value, label: &str) -> Result<Value> {
    let fields = simple_record(value, label, 1, &format!("expected <{label} VALUE>"))?;
    Ok(fields[0].clone())
}

pub(crate) fn record_string(value: &Value, label: &str) -> Result<String> {
    let fields = simple_record(value, label, 1, &format!("expected <{label} STRING>"))?;
    required_string(&fields[0], label)
}

pub(crate) fn record_ref(value: &Value, label: &str) -> Result<String> {
    let reference = record_string(value, label)?;
    crate::rules::require_ref(&reference, label)?;
    Ok(reference)
}

pub(crate) fn record_optional_ref(value: &Value, label: &str) -> Result<Option<String>> {
    let fields = simple_record(value, label, 1, &format!("expected <{label} OPTION>"))?;
    if is_record(&fields[0], "none", 0) {
        return Ok(None);
    }
    let some = simple_record(&fields[0], "some", 1, &format!("expected optional ref for {label}"))?;
    Ok(Some(required_ref(&some[0], label)?))
}

pub(crate) fn record_u64(value: &Value, label: &str) -> Result<u64> {
    let fields = simple_record(value, label, 1, &format!("expected <{label} U64>"))?;
    required_u64(&fields[0], label)
}

pub(crate) fn required_string(value: &Value, label: &str) -> Result<String> {
    value
        .as_str()
        .map(ToString::to_string)
        .ok_or_else(|| ProtocolError::artifact(format!("expected string for {label}")))
}

/// A `u64` integer; an integer outside `u64` refuses with the shell's out-of-range diagnostic.
pub(crate) fn required_u64(value: &Value, label: &str) -> Result<u64> {
    let Value::SignedInteger(integer) = value else {
        return Err(ProtocolError::artifact(format!("expected u64 for {label}")));
    };
    integer.to_u64().ok_or_else(|| {
        ProtocolError::artifact(format!(
            "u64 out of range for {label}: The value {} is out of range",
            super::admit::decimal(integer)
        ))
    })
}

pub(crate) fn required_ref(value: &Value, label: &str) -> Result<String> {
    let reference = required_string(value, label)?;
    crate::rules::require_ref(&reference, label)?;
    Ok(reference)
}

pub(crate) fn require_schema(value: &Value, expected: &str, label: &str) -> Result<()> {
    let actual = required_string(value, label)?;
    if actual == expected {
        return Ok(());
    }
    Err(ProtocolError::artifact(format!("expected {expected} for {label}, got {actual}")))
}
