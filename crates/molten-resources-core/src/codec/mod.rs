//! Readers and builders for the fields of canonical resource records.
//!
//! The readers keep the resource module's own refusal text (`expected <label ...>`,
//! `expected u64 for field`, ...), which differs from the shared `view` readers.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
mod integers;

use crate::checks::*;
use crate::refusal::*;

pub(crate) type PackedValue = molten_preserves_core::model::PackedValue;

/// The fields of `<label ...>` with exactly `arity` fields.
pub(crate) fn record_fields<'a>(value: &'a PackedValue, label: &'static str, arity: u64) -> Result<&'a [PackedValue]> {
    value
        .symbol_record_fields(label, arity)
        .ok_or(ResourceError::Decode(DecodeError::RecordShape { label }))
}

/// The single field of `<label field>`.
pub(crate) fn single_field<'a>(value: &'a PackedValue, label: &'static str) -> Result<&'a PackedValue> {
    match record_fields(value, label, 1)? {
        [field] => Ok(field),
        _ => Err(ResourceError::Decode(DecodeError::RecordShape { label })),
    }
}

pub(crate) fn required_string(value: &PackedValue, field: &'static str) -> Result<String> {
    value
        .as_str()
        .map(str::to_owned)
        .ok_or(ResourceError::Decode(DecodeError::ExpectedString { field }))
}

pub(crate) fn required_u64(value: &PackedValue, field: &'static str) -> Result<u64> {
    let PackedValue::SignedInteger(integer) = value else {
        return Err(ResourceError::Decode(DecodeError::ExpectedU64 { field }));
    };
    integer.to_u64().ok_or_else(|| {
        ResourceError::Decode(DecodeError::U64OutOfRange {
            field,
            value: integers::decimal_text(integer),
        })
    })
}

/// The string in `<label "...">`.
pub(crate) fn record_string(value: &PackedValue, label: &'static str) -> Result<String> {
    required_string(single_field(value, label)?, label)
}

/// The integer in `<label n>`.
pub(crate) fn record_u64(value: &PackedValue, label: &'static str) -> Result<u64> {
    required_u64(single_field(value, label)?, label)
}

/// The schema string a record carries in its first field must be `expected`.
pub(crate) fn require_schema(value: &PackedValue, expected: &'static str, field: FieldLabel) -> Result<()> {
    let actual = required_string(value, field.0)?;
    if actual == expected {
        return Ok(());
    }
    Err(ResourceError::Decode(DecodeError::SchemaMismatch {
        field: field.0,
        expected,
        actual,
    }))
}

/// `<none>` or `<some n>`.
pub(crate) fn optional_u64_value(value: Option<u64>) -> PackedValue {
    match value {
        None => molten_preserves_core::build::record("none", Vec::new()),
        Some(value) => {
            molten_preserves_core::build::record("some", vec![molten_preserves_core::build::u64_value(value)])
        }
    }
}

/// The optional integer in `<none>` or `<some n>`.
pub(crate) fn parse_optional_u64_value(value: &PackedValue) -> Result<Option<u64>> {
    if value.symbol_record_fields("none", 0).is_some() {
        return Ok(None);
    }
    let Some([inner]) = value.symbol_record_fields("some", 1) else {
        return Err(ResourceError::Decode(DecodeError::OptionalU64Shape));
    };
    required_u64(inner, "optional u64").map(Some)
}

/// The optional integer in `<label <none>>` or `<label <some n>>`.
pub(crate) fn parse_optional_u64_record(value: &PackedValue, label: &'static str) -> Result<Option<u64>> {
    parse_optional_u64_value(single_field(value, label)?)
}

/// The optional content ref in `<label <none>>` or `<label <some "blake3:...">>`.
pub(crate) fn parse_optional_ref_record(value: &PackedValue, label: &'static str) -> Result<Option<String>> {
    let optional = single_field(value, label)?;
    if optional.symbol_record_fields("none", 0).is_some() {
        return Ok(None);
    }
    let Some([inner]) = optional.symbol_record_fields("some", 1) else {
        return Err(ResourceError::Decode(DecodeError::OptionalRefShape { label }));
    };
    let reference = required_string(inner, label)?;
    require_ref(&reference, FieldLabel(label))?;
    Ok(Some(reference))
}

/// The items of `<label [...]>`.
pub(crate) fn field_sequence<'a>(value: &'a PackedValue, label: &'static str) -> Result<&'a [PackedValue]> {
    let PackedValue::Sequence(items) = single_field(value, label)? else {
        return Err(ResourceError::Decode(DecodeError::ExpectedSequence { label }));
    };
    Ok(items)
}

/// The canonical content refs of `<label ["blake3:..." ...]>`.
pub(crate) fn parse_ref_sequence(value: &PackedValue, label: &'static str) -> Result<Vec<String>> {
    field_sequence(value, label)?
        .iter()
        .map(|item| {
            let reference = required_string(item, label)?;
            require_ref(&reference, FieldLabel(label))?;
            Ok(reference)
        })
        .collect()
}

/// The `(name, status)` pairs of `<checks [<check name status> ...]>`.
pub(crate) fn parse_checks(value: &PackedValue) -> Result<Vec<(String, String)>> {
    field_sequence(value, "checks")?.iter().map(parse_check).collect()
}

/// One `<check name status>` entry.
fn parse_check(check: &PackedValue) -> Result<(String, String)> {
    let Some([name, status]) = check.symbol_record_fields("check", 2) else {
        return Err(ResourceError::Decode(DecodeError::CheckShape));
    };
    Ok((required_string(name, "check name")?, required_string(status, "check status")?))
}

/// Require a passing `name` check among `checks`.
pub(crate) fn require_check(checks: &[(String, String)], name: &'static str) -> Result<()> {
    if checks.iter().any(|(check, status)| check == name && status == "pass") {
        return Ok(());
    }
    Err(ResourceError::Decode(DecodeError::MissingPassingCheck { name }))
}
