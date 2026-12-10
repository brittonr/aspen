//! Field readers for verification-run receipts, with the traceability diagnostics.

use super::super::checks::*;
use crate::denial::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

fn single<'a>(
    value: &'a molten_preserves_core::model::PackedValue,
    label: &str,
) -> Result<&'a molten_preserves_core::model::PackedValue> {
    crate::packed::fields(value, label, 1)
        .map(|fields| &fields[0])
        .ok_or_else(|| EvidenceError::invalid(format!("expected <{label} ...> field")))
}

pub(super) fn require_schema(
    value: &molten_preserves_core::model::PackedValue,
    expected: &str,
    label: &str,
) -> Result<()> {
    let actual = value
        .as_str()
        .ok_or_else(|| EvidenceError::invalid(format!("expected schema string for {label}")))?;
    if actual == expected {
        Ok(())
    } else {
        Err(EvidenceError::invalid(format!("{label} schema {actual} did not match {expected}")))
    }
}

pub(super) fn record_string(value: &molten_preserves_core::model::PackedValue, label: &str) -> Result<String> {
    Ok(molten_preserves_core::view::required_string_field(single(value, label)?, label)?)
}

pub(super) fn record_ref(value: &molten_preserves_core::model::PackedValue, label: &str) -> Result<String> {
    let reference = record_string(value, label)?;
    validate_ref(&reference, label)?;
    Ok(reference)
}

pub(super) fn record_string_sequence(
    value: &molten_preserves_core::model::PackedValue,
    label: &str,
) -> Result<Vec<String>> {
    let items = crate::packed::items(single(value, label)?)
        .ok_or_else(|| EvidenceError::invalid(format!("expected sequence for {label}")))?;
    items
        .iter()
        .map(|item| Ok(molten_preserves_core::view::required_string_field(item, label)?))
        .collect()
}

pub(super) fn record_ref_sequence(
    value: &molten_preserves_core::model::PackedValue,
    label: &str,
) -> Result<Vec<String>> {
    let values = record_string_sequence(value, label)?;
    for reference in &values {
        validate_ref(reference, label)?;
    }
    Ok(values)
}

pub(super) fn record_i64(value: &molten_preserves_core::model::PackedValue, label: &str) -> Result<i64> {
    let integer = crate::packed::integer(single(value, label)?)
        .ok_or_else(|| EvidenceError::invalid(format!("expected signed integer for {label}")))?;
    crate::packed::i64_in_range(integer)
        .ok_or_else(|| EvidenceError::invalid(format!("signed integer for {label} is out of i64 range")))
}
