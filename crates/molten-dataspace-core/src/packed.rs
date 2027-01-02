//! Readers for the value shapes the dataspace kernel inspects directly.
//!
//! They mirror the `preserves` crate accessors the shell used: a record is "simple" when its label
//! is the given symbol, and an integer read as `u64` reports a value outside the range with the
//! crate's `The value {n} is out of range` text.

use molten_preserves_core::model::signed::*;
use molten_preserves_core::model::*;

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// The fields of a record labelled by the symbol `label`, of any arity.
pub(crate) fn symbol_record_any<'a>(value: &'a PackedValue, label: &str) -> Option<&'a [PackedValue]> {
    match value {
        PackedValue::Record(record) if record.label.as_symbol() == Some(label) => Some(&record.fields),
        PackedValue::Record(_)
        | PackedValue::Boolean(_)
        | PackedValue::Double(_)
        | PackedValue::SignedInteger(_)
        | PackedValue::String(_)
        | PackedValue::ByteString(_)
        | PackedValue::Symbol(_)
        | PackedValue::Sequence(_)
        | PackedValue::Set(_)
        | PackedValue::Dictionary(_)
        | PackedValue::Embedded(_) => None,
    }
}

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
    Some(integer.to_u64().ok_or_else(|| format!("The value {} is out of range", integer_decimal(integer))))
}

/// The decimal rendering of an arbitrary-width integer.
fn integer_decimal(integer: &PackedInteger) -> String {
    let bytes = integer.as_be_bytes();
    let mut magnitude = if integer.is_negative() {
        twos_complement_negate(bytes)
    } else {
        bytes.to_vec()
    };
    let mut digits = Vec::with_capacity(magnitude.len().saturating_mul(3));
    while magnitude.iter().any(|byte| *byte != 0) {
        let (quotient, digit) = divide_by_ten(&magnitude);
        magnitude = quotient;
        digits.push(digit);
    }
    if digits.is_empty() {
        digits.push(b'0');
    }
    if integer.is_negative() {
        digits.push(b'-');
    }
    digits.reverse();
    debug_assert!(!digits.is_empty());
    debug_assert!(digits.iter().all(|byte| byte.is_ascii_digit() || *byte == b'-'));
    String::from_utf8(digits).unwrap_or_default()
}

/// The magnitude of a negative two's-complement big-endian integer.
fn twos_complement_negate(bytes: &[u8]) -> Vec<u8> {
    let mut negated: Vec<u8> = bytes.iter().map(|byte| !byte).collect();
    for byte in negated.iter_mut().rev() {
        let (sum, carried) = byte.overflowing_add(1);
        *byte = sum;
        if !carried {
            break;
        }
    }
    negated
}

/// Divides a big-endian magnitude by ten and returns `(quotient, ascii_digit)`.
fn divide_by_ten(magnitude: &[u8]) -> (Vec<u8>, u8) {
    let mut quotient = Vec::with_capacity(magnitude.len());
    let mut remainder = 0_u16;
    for &byte in magnitude {
        let current = (remainder << 8) | u16::from(byte);
        // `remainder < 10`, so `current < 2560` and the quotient fits one byte.
        quotient.push(low_byte(current / 10));
        remainder = current % 10;
    }
    (quotient, u8::saturating_add(b'0', low_byte(remainder)))
}

/// The low byte of `value`, which the caller keeps below 256.
fn low_byte(value: u16) -> u8 {
    let [high, low] = value.to_be_bytes();
    debug_assert_eq!(high, 0, "the value fits one byte");
    low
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
        let string_labelled = PackedValue::record(PackedValue::string("cause"), Vec::new());
        assert_eq!(super::symbol_record_any(&value, "cause").map(<[_]>::len), Some(1));
        assert!(super::symbol_record_any(&value, "other").is_none());
        assert!(super::symbol_record_any(&string_labelled, "cause").is_none());
        assert!(super::is_symbol_record(&value, "cause", 1));
        assert!(!super::is_symbol_record(&value, "cause", 2));
    }
}
