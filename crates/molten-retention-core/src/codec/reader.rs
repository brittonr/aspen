//! Record readers shared by every artifact parser, with the messages the shell parsers produced.

use molten_preserves_core::model::*;

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

fn denial(message: impl Into<String>) -> crate::failure::KernelError {
    crate::failure::KernelError::invalid_harness(message)
}

/// The fields of `<label ...>` with exactly `arity` fields, or `message`.
pub fn expect_fields<'a>(
    value: &'a PackedValue,
    label: molten_preserves_core::view::FieldLabel<'_>,
    arity: u64,
    message: &str,
) -> crate::failure::Result<&'a [PackedValue]> {
    value.symbol_record_fields(label.as_str(), arity).ok_or_else(|| denial(message))
}

/// The single field of `<label value>`.
pub(super) fn single<'a>(value: &'a PackedValue, label: &str) -> crate::failure::Result<&'a PackedValue> {
    let fields =
        expect_fields(value, molten_preserves_core::view::FieldLabel(label), 1, &format!("expected <{label} ...>"))?;
    fields.first().ok_or_else(|| denial(format!("expected <{label} ...>")))
}

pub fn required_string(value: &PackedValue, label: &str) -> crate::failure::Result<String> {
    value.as_str().map(str::to_string).ok_or_else(|| denial(format!("expected string for {label}")))
}

/// `<label "text">`.
pub fn record_string(value: &PackedValue, label: &str) -> crate::failure::Result<String> {
    required_string(single(value, label)?, label)
}

/// `<label "blake3:...">`.
pub fn record_ref(value: &PackedValue, label: &str) -> crate::failure::Result<String> {
    let reference = record_string(value, label)?;
    crate::guard::require_ref(&reference, molten_preserves_core::view::FieldLabel(label))?;
    Ok(reference)
}

/// `<label "pass">` or `<label "deny">`.
pub fn record_pass_bool(value: &PackedValue, label: &str) -> crate::failure::Result<bool> {
    match record_string(value, label)?.as_str() {
        "pass" => Ok(true),
        "deny" => Ok(false),
        other => Err(denial(format!("expected pass or deny for {label}, got {other}"))),
    }
}

/// The inner value of `<some value>`, `None` for `<none>`, or the `<some ...>` shape denial.
pub(super) fn optional_inner<'a>(
    value: &'a PackedValue,
    kind: &str,
    label: molten_preserves_core::view::FieldLabel<'_>,
) -> crate::failure::Result<Option<&'a PackedValue>> {
    if value.symbol_record_fields("none", 0).is_some() {
        return Ok(None);
    }
    let fields = expect_fields(
        value,
        molten_preserves_core::view::FieldLabel("some"),
        1,
        &format!("expected optional {kind} for {}", label.as_str()),
    )?;
    Ok(fields.first())
}

/// `<label <none>>` or `<label <some "blake3:...">>`.
pub fn record_optional_ref(value: &PackedValue, label: &str) -> crate::failure::Result<Option<String>> {
    let field_label = molten_preserves_core::view::FieldLabel(label);
    let Some(inner) = optional_inner(single(value, label)?, "ref", field_label)? else {
        return Ok(None);
    };
    let reference = required_string(inner, label)?;
    crate::guard::require_ref(&reference, field_label)?;
    Ok(Some(reference))
}

/// `<none>` or `<some "text">`.
pub fn optional_record_string(value: &PackedValue, label: &str) -> crate::failure::Result<Option<String>> {
    let Some(inner) = optional_inner(value, "string", molten_preserves_core::view::FieldLabel(label))? else {
        return Ok(None);
    };
    required_string(inner, label).map(Some)
}

/// `<label <none>>` or `<label <some "text">>`.
pub fn record_optional_string(value: &PackedValue, label: &str) -> crate::failure::Result<Option<String>> {
    let fields =
        expect_fields(value, molten_preserves_core::view::FieldLabel(label), 1, &format!("expected {label} record"))?;
    let inner = fields.first().ok_or_else(|| denial(format!("expected {label} record")))?;
    optional_record_string(inner, label)
}

/// The unsigned integer in `value`, with the shell's denials.
fn required_u64(value: &PackedValue, label: &str) -> crate::failure::Result<u64> {
    let PackedValue::SignedInteger(number) = value else {
        return Err(denial(format!("expected u64 for {label}")));
    };
    number.to_u64().ok_or_else(|| {
        denial(format!(
            "u64 out of range for {label}: The value {} is out of range",
            super::numbers::decimal(number)
        ))
    })
}

/// `<label n>`.
pub fn record_u64(value: &PackedValue, label: &str) -> crate::failure::Result<u64> {
    required_u64(single(value, label)?, label)
}

/// `<label <none>>` or `<label <some n>>`.
pub fn record_optional_u64(value: &PackedValue, label: &str) -> crate::failure::Result<Option<u64>> {
    let Some(inner) = optional_inner(single(value, label)?, "u64", molten_preserves_core::view::FieldLabel(label))?
    else {
        return Ok(None);
    };
    required_u64(inner, label).map(Some)
}

pub use super::records::*;
