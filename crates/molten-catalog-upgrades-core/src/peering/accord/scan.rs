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
        _ => Err(KernelError::invalid_harness(format!("expected sequence for {label}"))),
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
            require_ref(&reference, label)?;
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
    if checks.iter().any(|(check, status)| check == name && status == "pass") {
        return Ok(());
    }
    Err(KernelError::invalid_harness(format!("peer bootstrap evidence missing passing {name} check")))
}

pub(super) fn require_schema(value: &PackedValue, expected: &str, field: &str) -> Result<()> {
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
            decimal(integer)
        ))
    })
}

/// The decimal text of an integer, as the shell's out-of-range diagnostic renders it.
fn decimal(integer: &signed::PackedInteger) -> String {
    if let Some(value) = integer.to_i128() {
        return value.to_string();
    }
    if let Some(value) = integer.to_u128() {
        return value.to_string();
    }
    wide_decimal(integer)
}

/// The decimal text of an integer wider than 128 bits, by long division of its magnitude.
fn wide_decimal(integer: &signed::PackedInteger) -> String {
    let mut magnitude = integer.as_be_bytes().to_vec();
    if integer.is_negative() {
        negate(&mut magnitude);
    }
    let bound = magnitude.len().saturating_mul(3).saturating_add(1);
    let mut digits = Vec::with_capacity(bound);
    for _digit in 0..bound {
        if magnitude.iter().all(|byte| *byte == 0) {
            break;
        }
        digits.push(char::from(b'0' + divide_by_ten(&mut magnitude)));
    }
    let sign = if integer.is_negative() { "-" } else { "" };
    format!("{sign}{}", digits.iter().rev().collect::<String>())
}

/// Two's-complement negation in place.
fn negate(bytes: &mut [u8]) {
    let mut has_carry = true;
    for byte in bytes.iter_mut().rev() {
        let (sum, is_overflow) = (!*byte).overflowing_add(u8::from(has_carry));
        *byte = sum;
        has_carry = is_overflow;
    }
}

/// Divides the big-endian magnitude by ten in place, returning the remainder.
fn divide_by_ten(bytes: &mut [u8]) -> u8 {
    let mut remainder = 0u16;
    for byte in bytes.iter_mut() {
        // `remainder < 10`, so `current < 2560` and `current / 10 < 256`: the low byte is exact.
        let current = (remainder << 8) | u16::from(*byte);
        *byte = (current / 10).to_le_bytes()[0];
        remainder = current % 10;
    }
    remainder.to_le_bytes()[0]
}
