//! Field readers over upgrade records. Shape, string and sequence denials are the shared
//! [`molten_preserves_core::view`] texts; references, optionals, integers and booleans keep the
//! upgrade module's own texts (an optional also admits a bare string, as the shell did).

use molten_preserves_core::model::*;

use super::*;
use crate::failure::*;
use crate::migrations::limits::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// The fields of the outer `<label ...>` record, denied as `expected <label ...>`.
pub(crate) fn top_record<'a>(value: &'a PackedValue, label: &str, arity: u64) -> Result<&'a [PackedValue]> {
    value
        .symbol_record_fields(label, arity)
        .ok_or_else(|| KernelError::invalid_harness(format!("expected <{label} ...>")))
}

pub(crate) fn required_string(value: &PackedValue, field: &str) -> Result<String> {
    Ok(molten_preserves_core::view::required_string_field(value, field)?)
}

pub(crate) fn required_sequence<'a>(value: &'a PackedValue, field: &str) -> Result<&'a [PackedValue]> {
    Ok(molten_preserves_core::view::required_sequence_field(value, field)?)
}

pub(crate) fn required_u64(value: &PackedValue, field: &str) -> Result<u64> {
    let PackedValue::SignedInteger(integer) = value else {
        return Err(KernelError::invalid_harness(format!("expected u64 for {field}")));
    };
    integer.to_u64().ok_or_else(|| {
        KernelError::invalid_harness(format!(
            "u64 out of range for {field}: The value {} is out of range",
            numerals::decimal(integer)
        ))
    })
}

pub(crate) fn required_bool(value: &PackedValue, field: &str) -> Result<bool> {
    match value {
        PackedValue::Boolean(value) => Ok(*value),
        PackedValue::Double(_)
        | PackedValue::SignedInteger(_)
        | PackedValue::String(_)
        | PackedValue::ByteString(_)
        | PackedValue::Symbol(_)
        | PackedValue::Record(_)
        | PackedValue::Sequence(_)
        | PackedValue::Set(_)
        | PackedValue::Dictionary(_)
        | PackedValue::Embedded(_) => Err(KernelError::invalid_harness(format!("expected bool for {field}"))),
    }
}

pub(crate) fn record_string(value: &PackedValue, label: &str) -> Result<String> {
    required_string(molten_preserves_core::view::single_record_field(value, label)?, label)
}

pub(crate) fn record_ref(value: &PackedValue, label: &str) -> Result<String> {
    Ok(REFS.required_ref(molten_preserves_core::view::single_record_field(value, label)?, label)?)
}

pub(crate) fn record_optional_ref(value: &PackedValue, label: &str) -> Result<Option<String>> {
    parse_optional(molten_preserves_core::view::single_record_field(value, label)?, |value| {
        Ok(REFS.required_ref(value, "optional ref")?)
    })
}

pub(crate) fn record_optional_u64(value: &PackedValue, label: &str) -> Result<Option<u64>> {
    parse_optional(molten_preserves_core::view::single_record_field(value, label)?, |value| {
        required_u64(value, "optional u64")
    })
}

pub(crate) fn record_ref_sequence(value: &PackedValue, label: &str) -> Result<Vec<String>> {
    parse_ref_sequence_value(molten_preserves_core::view::single_record_field(value, label)?, label)
}

pub(crate) fn parse_optional_string_value(value: &PackedValue) -> Result<Option<String>> {
    parse_optional(value, |value| required_string(value, "optional string"))
}

/// `<none>`, `<some x>`, or a bare `x`.
fn parse_optional<T>(value: &PackedValue, read: impl Fn(&PackedValue) -> Result<T>) -> Result<Option<T>> {
    if value.symbol_record_fields("none", 0).is_some() {
        return Ok(None);
    }
    match value.symbol_record_fields("some", 1) {
        Some(some) => read(&some[0]).map(Some),
        None => read(value).map(Some),
    }
}

pub(crate) fn parse_ref_sequence_value(value: &PackedValue, label: &str) -> Result<Vec<String>> {
    let items = required_sequence(value, label)?;
    ensure_count_at_most(items.len(), MAX_UPGRADE_REFS, label)?;
    let mut refs = Vec::with_capacity(items.len());
    for item in items {
        push(&mut refs, REFS.required_ref(item, label)?, MAX_UPGRADE_REFS, label)?;
    }
    Ok(refs)
}
