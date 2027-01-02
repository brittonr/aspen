//! Readers for the lifecycle record fields, mirroring the `preserves` accessors the shell used:
//! a record matches only its symbol label and exact arity, a sequence is a Preserves sequence
//! (never a set), and a string is a Preserves string (never a symbol).

use molten_preserves_core::model::*;

use crate::denial::*;
use crate::phases::values::*;
use crate::phases::vocabulary::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

const FIELD_VALUE_INDEX: usize = 0;
const FIELD_RECORD_ARITY: u64 = 1;
const EMPTY_RECORD_ARITY: u64 = 0;

pub(crate) fn simple_record<'a>(value: &'a PackedValue, label: &str, arity: u64) -> Result<&'a [PackedValue]> {
    value
        .symbol_record_fields(label, arity)
        .ok_or_else(|| denial(format!("expected <{label} ...> with arity {arity}")))
}

pub(crate) fn simple_record_field<'a>(value: &'a PackedValue, label: &str, arity: u64) -> Result<&'a [PackedValue]> {
    value
        .symbol_record_fields(label, arity)
        .ok_or_else(|| denial(format!("expected <{label} ...> field with arity {arity}")))
}

/// The single field of `<label x>`.
fn single_field<'a>(value: &'a PackedValue, label: &str) -> Result<&'a PackedValue> {
    let field = simple_record_field(value, label, FIELD_RECORD_ARITY)?;
    Ok(&field[FIELD_VALUE_INDEX])
}

pub(crate) fn required_string(value: &PackedValue, field: &str) -> Result<String> {
    value.as_str().map(ToOwned::to_owned).ok_or_else(|| denial(format!("expected string for {field}")))
}

pub(crate) fn record_string(value: &PackedValue, label: &str) -> Result<String> {
    required_string(single_field(value, label)?, label)
}

pub(crate) fn record_u64(value: &PackedValue, label: &str) -> Result<u64> {
    crate::wire::as_u64(single_field(value, label)?)
        .ok_or_else(|| denial(format!("expected u64 for {label}")))?
        .map_err(|error| denial(format!("u64 out of range for {label}: {error}")))
}

pub(crate) fn record_state(value: &PackedValue, label: &str) -> Result<State> {
    parse_state(&record_string(value, label)?)
}

pub(crate) fn record_string_sequence(value: &PackedValue, label: &str) -> Result<Vec<String>> {
    let PackedValue::Sequence(items) = single_field(value, label)? else {
        return Err(denial(format!("expected sequence for {label}")));
    };
    items.iter().map(|item| required_string(item, label)).collect()
}

pub(crate) fn record_optional_ref(value: &PackedValue, label: &str) -> Result<Option<String>> {
    let optional = single_field(value, label)?;
    if crate::wire::is_symbol_record(optional, "none", EMPTY_RECORD_ARITY) {
        return Ok(None);
    }
    let some = optional
        .symbol_record_fields("some", FIELD_RECORD_ARITY)
        .ok_or_else(|| denial(format!("expected optional ref for {label}")))?;
    let reference = required_string(&some[FIELD_VALUE_INDEX], label)?;
    validate_content_ref(&reference)?;
    Ok(Some(reference))
}

pub(crate) fn require_schema(
    value: &PackedValue,
    expected: &str,
    field: molten_preserves_core::view::FieldLabel<'_>,
) -> Result<()> {
    let actual = required_string(value, field.as_str())?;
    if actual != expected {
        return Err(denial(format!("expected {} schema {expected}, got {actual}", field.as_str())));
    }
    Ok(())
}
