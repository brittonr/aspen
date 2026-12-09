//! Field readers for chain artifacts, with the chain diagnostics.

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// The fields of `<label ...>`, or `missing` as the refusal.
pub(crate) fn record<'a>(
    value: &'a molten_preserves_core::model::PackedValue,
    label: &str,
    arity: u64,
    missing: &str,
) -> Result<&'a [molten_preserves_core::model::PackedValue]> {
    crate::packed::fields(value, label, arity).ok_or_else(|| EvidenceError::invalid(missing))
}

pub(crate) fn required_string(value: &molten_preserves_core::model::PackedValue, field: &str) -> Result<String> {
    Ok(molten_preserves_core::view::required_string_field(value, field)?)
}

fn required_u64(value: &molten_preserves_core::model::PackedValue, field: &str) -> Result<u64> {
    let integer =
        crate::packed::integer(value).ok_or_else(|| EvidenceError::invalid(format!("expected u64 for {field}")))?;
    crate::packed::u64_in_range(integer)
        .map_err(|detail| EvidenceError::invalid(format!("u64 out of range for {field}: {detail}")))
}

fn single<'a>(
    value: &'a molten_preserves_core::model::PackedValue,
    label: &str,
    missing: &str,
) -> Result<&'a molten_preserves_core::model::PackedValue> {
    Ok(&record(value, label, 1, missing)?[0])
}

/// The string in `<label "...">`.
pub(crate) fn record_string(
    value: &molten_preserves_core::model::PackedValue,
    label: &str,
    field: &str,
) -> Result<String> {
    let inner = single(value, label, &format!("expected <{label} ...> for {field}"))?;
    required_string(inner, field)
}

/// The `u64` in `<label n>`.
pub(super) fn record_u64(value: &molten_preserves_core::model::PackedValue, label: &str, field: &str) -> Result<u64> {
    let inner = single(value, label, &format!("expected <{label} ...> for {field}"))?;
    required_u64(inner, field)
}

/// `<label <none>>` or `<label <some "...">>`.
pub(crate) fn record_optional_ref(
    value: &molten_preserves_core::model::PackedValue,
    label: &str,
) -> Result<Option<String>> {
    let inner = single(value, label, &format!("expected <{label} ...> optional ref"))?;
    optional_ref(inner, label, &format!("expected <some ref> or <none> for {label}"))
}

/// `<none>` or `<some "...">`, refusing any other shape with `shape_error`.
pub(crate) fn optional_ref(
    value: &molten_preserves_core::model::PackedValue,
    field: &str,
    shape_error: &str,
) -> Result<Option<String>> {
    if crate::packed::fields(value, "none", 0).is_some() {
        return Ok(None);
    }
    match crate::packed::fields(value, "some", 1) {
        Some(some) => required_string(&some[0], field).map(Some),
        None => Err(EvidenceError::invalid(shape_error)),
    }
}

/// The strings in `<label [...]>`.
pub(crate) fn record_ref_sequence(
    value: &molten_preserves_core::model::PackedValue,
    label: &str,
) -> Result<Vec<String>> {
    let inner = single(value, label, &format!("expected <{label} ...> ref sequence"))?;
    let items =
        crate::packed::items(inner).ok_or_else(|| EvidenceError::invalid(format!("expected sequence for {label}")))?;
    items.iter().map(|item| required_string(item, label)).collect()
}

/// Requires a schema string, refusing with `unsupported {field} {actual}; expected {expected}`.
pub(crate) fn require_schema(
    value: &molten_preserves_core::model::PackedValue,
    expected: &str,
    field: &str,
) -> Result<()> {
    let actual = required_string(value, field)?;
    if actual == expected {
        Ok(())
    } else {
        Err(EvidenceError::invalid(format!("unsupported {field} {actual}; expected {expected}")))
    }
}
