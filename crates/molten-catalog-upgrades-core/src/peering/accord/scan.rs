//! Field readers for bootstrap records, denying with the bootstrap shell's own messages.

use molten_preserves_core::model::*;

use super::rules::*;
use crate::failure::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// The fields of `<label ...>` with exactly `arity` fields, or `denial()`.
pub(super) fn record_fields<'a>(
    value: &'a PackedValue,
    label: &str,
    arity: u64,
    denial: impl FnOnce() -> String,
) -> Result<&'a [PackedValue]> {
    value.symbol_record_fields(label, arity).ok_or_else(|| KernelError::invalid_harness(denial()))
}

/// The single field of `<label value>`.
fn labelled<'a>(value: &'a PackedValue, label: &str) -> Result<&'a PackedValue> {
    let fields = record_fields(value, label, 1, || format!("expected <{label} ...>"))?;
    Ok(&fields[0])
}

pub(super) fn record_string(value: &PackedValue, label: &str) -> Result<String> {
    required_string(labelled(value, label)?, label)
}

pub(super) fn record_u64(value: &PackedValue, label: &str) -> Result<u64> {
    required_u64(labelled(value, label)?, label)
}

/// The items of `<label [...]>`.
pub(super) fn field_sequence<'a>(value: &'a PackedValue, label: &str) -> Result<&'a [PackedValue]> {
    match labelled(value, label)? {
        PackedValue::Sequence(items) => Ok(items),
        PackedValue::Boolean(_)
        | PackedValue::Double(_)
        | PackedValue::SignedInteger(_)
        | PackedValue::String(_)
        | PackedValue::ByteString(_)
        | PackedValue::Symbol(_)
        | PackedValue::Record(_)
        | PackedValue::Set(_)
        | PackedValue::Dictionary(_)
        | PackedValue::Embedded(_) => Err(KernelError::invalid_harness(format!("expected sequence for {label}"))),
    }
}

pub(super) fn parse_string_sequence(value: &PackedValue, label: &str) -> Result<Vec<String>> {
    field_sequence(value, label)?.iter().map(|item| required_string(item, label)).collect()
}

pub(super) fn parse_ref_sequence(value: &PackedValue, label: &str) -> Result<Vec<String>> {
    field_sequence(value, label)?
        .iter()
        .map(|item| {
            let reference = required_string(item, label)?;
            require_ref(&reference, molten_preserves_core::view::FieldLabel(label))?;
            Ok(reference)
        })
        .collect()
}

/// `<label <none>>` or `<label <some n>>`.
pub(super) fn parse_optional_u64(value: &PackedValue, label: &str) -> Result<Option<u64>> {
    let optional = labelled(value, label)?;
    if optional.symbol_record_fields("none", 0).is_some() {
        return Ok(None);
    }
    match optional.symbol_record_fields("some", 1) {
        Some(some) => required_u64(&some[0], label).map(Some),
        None => Err(KernelError::invalid_harness(format!("expected optional u64 for {label}"))),
    }
}

/// The `(name, status)` pairs of `<checks [<check name status> ...]>`.
pub(super) fn parse_checks(value: &PackedValue) -> Result<Vec<(String, String)>> {
    field_sequence(value, "checks")?.iter().map(parse_check).collect()
}

fn parse_check(check: &PackedValue) -> Result<(String, String)> {
    let fields = record_fields(check, "check", 2, || "expected peer bootstrap check".to_string())?;
    Ok((required_string(&fields[0], "check name")?, required_string(&fields[1], "check status")?))
}

pub(super) fn require_check(checks: &[(String, String)], name: &str) -> Result<()> {
    if molten_preserves_core::view::has_passing_check(checks, name) {
        return Ok(());
    }
    Err(KernelError::invalid_harness(format!("peer bootstrap evidence missing passing {name} check")))
}

pub(super) fn require_schema(
    value: &PackedValue,
    expected: &str,
    field: molten_preserves_core::view::FieldLabel<'_>,
) -> Result<()> {
    let field = field.as_str();
    let actual = required_string(value, field)?;
    if actual != expected {
        return Err(KernelError::invalid_harness(format!("expected {field} {expected}, got {actual}")));
    }
    Ok(())
}

fn required_string(value: &PackedValue, field: &str) -> Result<String> {
    value
        .as_str()
        .map(ToOwned::to_owned)
        .ok_or_else(|| KernelError::invalid_harness(format!("expected string for {field}")))
}

fn required_u64(value: &PackedValue, field: &str) -> Result<u64> {
    let PackedValue::SignedInteger(integer) = value else {
        return Err(KernelError::invalid_harness(format!("expected u64 for {field}")));
    };
    integer.to_u64().ok_or_else(|| {
        KernelError::invalid_harness(format!(
            "u64 out of range for {field}: The value {} is out of range",
            integer.to_decimal_string()
        ))
    })
}
