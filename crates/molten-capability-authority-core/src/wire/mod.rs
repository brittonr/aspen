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

/// `<{label} "{value}">`.
pub(crate) fn text_field(label: &str, value: &str) -> PackedValue {
    record(label, vec![string(value)])
}

/// `<{label} ["..." ...]>`, the strings written as given.
pub(crate) fn strings_field(label: &str, values: &[String]) -> PackedValue {
    record(label, vec![refs_sequence(values)])
}

/// `<none>` or `<some n>`.
pub(crate) fn optional_u64_value(value: Option<u64>) -> PackedValue {
    value.map_or_else(|| record("none", Vec::new()), |value| record("some", vec![u64_value(value)]))
}

/// `<checks [<check name "pass"> ...]>`.
pub(crate) fn passing_checks(names: &[&str]) -> PackedValue {
    let checks = names.iter().map(|name| (*name, "pass")).collect::<Vec<_>>();
    checks_value(&checks)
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
pub(crate) fn require_supported_schema(value: &PackedValue, expected: &'static str, field: &'static str) -> Result<()> {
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
