//! Readers for the value shapes the service FSM kernel inspects directly.
//!
//! They mirror the `preserves` crate accessors the shell used: a record is "simple" when its label
//! is the given symbol, and an integer read as `u64` reports a value outside the range with the
//! crate's `The value {n} is out of range` text.

use molten_preserves_core::model::*;

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// Whether `value` is a record labelled by the symbol `label` with exactly `arity` fields.
pub(crate) fn is_symbol_record(value: &PackedValue, label: &str, arity: u64) -> bool {
    value.symbol_record_fields(label, arity).is_some()
}

/// The integer in `value` as `u64`: `None` when it is not an integer, the out-of-range text when
/// it is an integer outside `0..=u64::MAX`.
pub(crate) fn as_u64(value: &PackedValue) -> Option<Result<u64, String>> {
    let PackedValue::SignedInteger(integer) = value else {
        return None;
    };
    Some(integer.to_u64().ok_or_else(|| format!("The value {} is out of range", integer.to_decimal_string())))
}

/// Validates a Preserves string value as a canonical content ref under `field`.
pub(crate) fn checked_ref(
    value: &PackedValue,
    field: &str,
    make_err: fn(String) -> crate::denial::KernelError,
    check_ref: fn(&str, molten_preserves_core::view::FieldLabel<'_>) -> crate::denial::Result<()>,
) -> crate::denial::Result<String> {
    let reference = value
        .as_str()
        .map(ToOwned::to_owned)
        .ok_or_else(|| make_err(format!("expected string for {field}")))?;
    check_ref(&reference, molten_preserves_core::view::FieldLabel(field))?;
    Ok(reference)
}

/// Validates an optional content reference when present.
pub(crate) fn checked_optional_ref(
    reference: Option<&str>,
    field: &str,
    check_ref: fn(&str, molten_preserves_core::view::FieldLabel<'_>) -> crate::denial::Result<()>,
) -> crate::denial::Result<()> {
    reference.map_or(Ok(()), |reference| check_ref(reference, molten_preserves_core::view::FieldLabel(field)))
}

/// Validates a schema string field against `expected`.
pub(crate) fn checked_schema(
    value: &PackedValue,
    expected: &str,
    label: molten_preserves_core::view::FieldLabel<'_>,
    make_err: fn(String) -> crate::denial::KernelError,
) -> crate::denial::Result<()> {
    let actual = value.as_str().ok_or_else(|| make_err(format!("expected string for {}", label.as_str())))?;
    if actual == expected {
        Ok(())
    } else {
        Err(make_err(format!("expected {expected} for {}, got {actual}", label.as_str())))
    }
}

#[cfg(test)]
mod tests {
    use molten_preserves_core::model::*;

    #[test]
    fn integers_outside_u64_render_the_preserves_out_of_range_text() {
        let above = PackedValue::from(u128::from(u64::MAX) + 1);
        let negative = PackedValue::from(-1_i64);
        let huge_negative = PackedValue::from(i128::MIN);
        assert_eq!(super::as_u64(&PackedValue::from(42_u64)), Some(Ok(42)));
        assert_eq!(super::as_u64(&above), Some(Err("The value 18446744073709551616 is out of range".into())));
        assert_eq!(super::as_u64(&negative), Some(Err("The value -1 is out of range".into())));
        assert_eq!(
            super::as_u64(&huge_negative),
            Some(Err("The value -170141183460469231731687303715884105728 is out of range".into()))
        );
        assert_eq!(super::as_u64(&PackedValue::string("7")), None);
    }

    #[test]
    fn simple_records_match_only_their_symbol_label() {
        let value = molten_preserves_core::build::record("cause", vec![PackedValue::string("x")]);
        let string_labelled = PackedValue::record(PackedValue::string("cause"), vec![PackedValue::string("x")]);
        assert!(super::is_symbol_record(&value, "cause", 1));
        assert!(!super::is_symbol_record(&value, "other", 1));
        assert!(!super::is_symbol_record(&string_labelled, "cause", 1));
        assert!(!super::is_symbol_record(&value, "cause", 2));
    }
}
