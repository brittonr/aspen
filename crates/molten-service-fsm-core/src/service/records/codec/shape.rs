//! Field encoders and readers of the service records.
//!
//! The readers mirror the shell's `preserves` accessors: a single-field record matches only its
//! symbol label with exactly one field, strings are string values only, sequences are sequence
//! values only, and an integer outside `u64` reports the `preserves` out-of-range text.

use molten_preserves_core::model::*;

use super::super::rules::*;
use crate::denial::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// The fields of `<label ...>` with exactly `arity` fields.
pub(super) fn labelled_fields<'a>(value: &'a PackedValue, label: &str, arity: u64) -> Result<&'a [PackedValue]> {
    value.symbol_record_fields(label, arity).ok_or_else(|| denied(format!("expected <{label} ...>")))
}

pub(super) fn parse_unit_id_sequence(value: &PackedValue, label: &str) -> Result<Vec<String>> {
    let values = field_sequence(value, label)?;
    ensure_count_at_most(values.len(), MaxCount(MAX_SERVICE_IDS), label)?;
    let field = molten_preserves_core::view::FieldLabel(label);
    values
        .iter()
        .map(|value| {
            let service_id = required_string(value, label)?;
            validate_unit_id(&service_id, field)?;
            Ok(service_id)
        })
        .collect()
}

pub(super) fn parse_ref_sequence(value: &PackedValue, label: &str) -> Result<Vec<String>> {
    let values = field_sequence(value, label)?;
    ensure_count_at_most(values.len(), MaxCount(MAX_SERVICE_REFS), label)?;
    values.iter().map(|value| required_ref(value, label)).collect()
}

pub(super) fn parse_string_sequence(value: &PackedValue, label: &str) -> Result<Vec<String>> {
    let values = field_sequence(value, label)?;
    ensure_count_at_most(values.len(), MaxCount(MAX_SERVICE_DIAGNOSTICS), label)?;
    values.iter().map(|value| required_string(value, label)).collect()
}

fn field_sequence<'a>(value: &'a PackedValue, label: &str) -> Result<&'a [PackedValue]> {
    match single_field(value, label)? {
        PackedValue::Sequence(values) => Ok(values),
        PackedValue::Boolean(_)
        | PackedValue::Double(_)
        | PackedValue::SignedInteger(_)
        | PackedValue::String(_)
        | PackedValue::ByteString(_)
        | PackedValue::Symbol(_)
        | PackedValue::Record(_)
        | PackedValue::Set(_)
        | PackedValue::Dictionary(_)
        | PackedValue::Embedded(_) => Err(denied(format!("expected sequence for {label}"))),
    }
}

/// The `(name, status)` pairs of `<checks [<check name status> ...]>`.
pub(super) fn parse_checks(value: &PackedValue) -> Result<Vec<(String, String)>> {
    let values = field_sequence(value, "checks")?;
    ensure_count_at_most(values.len(), MaxCount(MAX_SERVICE_CHECKS), "service checks")?;
    values.iter().map(parse_check).collect()
}

fn parse_check(check: &PackedValue) -> Result<(String, String)> {
    let [name, status] = check.symbol_record_fields("check", 2).ok_or_else(|| denied("expected service check"))? else {
        return Err(denied("expected service check"));
    };
    Ok((required_string(name, "check name")?, required_string(status, "check status")?))
}

pub(super) fn require_check(
    checks: &[(String, String)],
    name: &str,
    context: molten_preserves_core::view::FieldLabel<'_>,
) -> Result<()> {
    if molten_preserves_core::view::has_passing_check(checks, name) {
        Ok(())
    } else {
        Err(denied(format!("{} missing passing {name} check", context.as_str())))
    }
}

pub(super) fn record_string(value: &PackedValue, label: &str) -> Result<String> {
    required_string(single_field(value, label)?, label)
}

pub(super) fn record_ref(value: &PackedValue, label: &str) -> Result<String> {
    let reference = record_string(value, label)?;
    require_ref(&reference, molten_preserves_core::view::FieldLabel(label))?;
    Ok(reference)
}

/// The reference in `<label <none>>`, `<label <some "blake3:...">>` or the legacy bare
/// `<label "blake3:...">`, all of which the shell accepted.
pub(super) fn record_optional_ref(value: &PackedValue, label: &str) -> Result<Option<String>> {
    let field = single_field(value, label)?;
    if field.symbol_record_fields("none", 0).is_some() {
        return Ok(None);
    }
    if let Some([some]) = field.symbol_record_fields("some", 1) {
        return required_ref(some, "optional service ref").map(Some);
    }
    required_ref(field, "optional service ref").map(Some)
}

pub(super) fn record_u64(value: &PackedValue, label: &str) -> Result<u64> {
    let field = single_field(value, label)?;
    crate::wire::as_u64(field)
        .ok_or_else(|| denied(format!("expected u64 for {label}")))?
        .map_err(|error| denied(format!("u64 out of range for {label}: {error}")))
}

pub(super) fn require_schema(
    value: &PackedValue,
    expected: &str,
    field: molten_preserves_core::view::FieldLabel<'_>,
) -> Result<()> {
    let actual = required_string(value, field.as_str())?;
    if actual == expected {
        Ok(())
    } else {
        Err(denied(format!("expected {} {expected}, got {actual}", field.as_str())))
    }
}

fn single_field<'a>(value: &'a PackedValue, label: &str) -> Result<&'a PackedValue> {
    match labelled_fields(value, label, 1)? {
        [field] => Ok(field),
        _ => Err(denied(format!("expected <{label} ...>"))),
    }
}

fn required_ref(value: &PackedValue, field: &str) -> Result<String> {
    let reference = required_string(value, field)?;
    require_ref(&reference, molten_preserves_core::view::FieldLabel(field))?;
    Ok(reference)
}

fn required_string(value: &PackedValue, field: &str) -> Result<String> {
    value.as_str().map(ToOwned::to_owned).ok_or_else(|| denied(format!("expected string for {field}")))
}
