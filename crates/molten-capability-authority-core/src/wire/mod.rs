//! Record builders and field readers shared by the authority, token, claim, and effect records.
//!
//! Builders produce the exact `PackedValue` shapes the shell's `IOValue` builders produced, so
//! every record keeps its canonical bytes and `blake3:` identity. Readers deny with the shell
//! messages through [`RecordError`] or the shared [`molten_preserves_core::view::ViewError`].

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
mod fault;
mod numerals;

pub use fault::RecordError;
use molten_preserves_core::build::*;
use molten_preserves_core::model::*;
pub use numerals::integer_decimal;

use crate::denial::*;

/// Static diagnostic field label identifying a validated wire/record field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FieldLabel(pub &'static str);

/// Preserves record label distinguishing a record tag from its string payload.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct RecordTag<'a>(pub(crate) &'a str);

/// Pair of string slices compared in constant time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct TextPair<'a> {
    pub(crate) left: &'a str,
    pub(crate) right: &'a str,
}

/// `<{label} "{value}">`.
pub(crate) fn text_field(label: RecordTag<'_>, value: &str) -> PackedValue {
    record(label.0, vec![string(value)])
}

/// `<{label} ["..." ...]>`, the strings written as given.
pub(crate) fn strings_field(label: &str, values: &[String]) -> PackedValue {
    record(label, vec![refs_sequence(values)])
}

/// The single field of `<{label} field>`, denied as `expected <{label} ...>`.
pub(crate) fn labelled<'a>(value: &'a PackedValue, label: &str) -> Result<&'a PackedValue> {
    let Some([field]) = value.symbol_record_fields(label, 1) else {
        return Err(RecordError::RecordExpected {
            label: String::from(label),
        }
        .into());
    };
    Ok(field)
}

/// The integer in `value` as `u64`, with the shell's not-an-integer and out-of-range messages.
pub(crate) fn required_u64(value: &PackedValue, field: &str) -> Result<u64> {
    let PackedValue::SignedInteger(integer) = value else {
        return Err(RecordError::ExpectedU64 {
            field: String::from(field),
        }
        .into());
    };
    integer.to_u64().ok_or_else(|| {
        RecordError::U64OutOfRange {
            field: String::from(field),
            decimal: integer_decimal(integer),
        }
        .into()
    })
}

/// The string `value` holds, denied as `expected string for {field}`.
pub(crate) fn required_text(value: &PackedValue, field: &str) -> Result<String> {
    Ok(molten_preserves_core::view::required_string_field(value, field)?)
}

/// Denies a schema string other than `expected` as `unsupported {field} {actual}; expected ...`.
pub(crate) fn require_supported_schema(value: &PackedValue, expected: &'static str, field: FieldLabel) -> Result<()> {
    let field = field.0;
    let actual = required_text(value, field)?;
    if actual == expected {
        return Ok(());
    }
    Err(RecordError::UnsupportedSchema {
        field,
        expected,
        actual,
    }
    .into())
}

/// Constant-time equality comparison over UTF-8 byte slices of equal length.
pub(crate) fn constant_time_eq_str(pair: TextPair<'_>) -> bool {
    let left_bytes = pair.left.as_bytes();
    let right_bytes = pair.right.as_bytes();
    if left_bytes.len() != right_bytes.len() {
        return false;
    }
    let mut diff = 0_u8;
    for (&a, &b) in left_bytes.iter().zip(right_bytes.iter()) {
        diff |= a ^ b;
    }
    diff == 0
}
