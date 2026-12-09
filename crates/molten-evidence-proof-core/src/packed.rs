//! Primitive `PackedValue` accessors the evidence parsers share. Each parser keeps its own
//! diagnostics; these only answer shape questions, like the `IOValue` accessors the parsers used.

/// The fields of `<label ...>` with exactly `arity` fields.
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
pub(crate) fn fields<'a>(
    value: &'a molten_preserves_core::model::PackedValue,
    label: &str,
    arity: u64,
) -> Option<&'a [molten_preserves_core::model::PackedValue]> {
    value.symbol_record_fields(label, arity)
}

/// The items of a sequence.
pub(crate) fn items(
    value: &molten_preserves_core::model::PackedValue,
) -> Option<&[molten_preserves_core::model::PackedValue]> {
    match value {
        molten_preserves_core::model::PackedValue::Sequence(items) => Some(items),
        _ => None,
    }
}

/// The integer of a signed-integer value.
pub(crate) fn integer(
    value: &molten_preserves_core::model::PackedValue,
) -> Option<&molten_preserves_core::model::signed::PackedInteger> {
    match value {
        molten_preserves_core::model::PackedValue::SignedInteger(integer) => Some(integer),
        _ => None,
    }
}

/// A `u64`, or the out-of-range diagnostic the `preserves` crate renders for any other integer.
pub(crate) fn u64_in_range(integer: &molten_preserves_core::model::signed::PackedInteger) -> Result<u64, String> {
    integer.to_u64().ok_or_else(|| out_of_range(integer))
}

/// An `i64`, or `None` for an integer outside its range.
pub(crate) fn i64_in_range(integer: &molten_preserves_core::model::signed::PackedInteger) -> Option<i64> {
    integer.to_i128().and_then(|value| i64::try_from(value).ok())
}

/// `The value {n} is out of range`, with `n` in decimal.
fn out_of_range(integer: &molten_preserves_core::model::signed::PackedInteger) -> String {
    format!("The value {} is out of range", decimal(integer))
}

/// The decimal rendering of an arbitrary-width two's-complement integer.
pub(crate) fn decimal(integer: &molten_preserves_core::model::signed::PackedInteger) -> String {
    if let Some(value) = integer.to_i128() {
        return value.to_string();
    }
    if let Some(value) = integer.to_u128() {
        return value.to_string();
    }
    let is_negative = integer.is_negative();
    let mut magnitude = integer.as_be_bytes().to_vec();
    if is_negative {
        negate(&mut magnitude);
    }
    // Each byte contributes fewer than three decimal digits; one more slot holds the sign.
    let mut digits = Vec::with_capacity(magnitude.len().saturating_mul(3).saturating_add(1));
    while magnitude.iter().any(|byte| *byte != 0) {
        digits.push(char::from(b'0' + divide_by_ten(&mut magnitude)));
    }
    if is_negative {
        digits.push('-');
    }
    digits.iter().rev().collect()
}

/// Two's-complement negation in place: invert every bit, then add one.
fn negate(bytes: &mut [u8]) {
    let mut has_carry = true;
    for byte in bytes.iter_mut().rev() {
        let (sum, is_overflow) = (!*byte).overflowing_add(u8::from(has_carry));
        *byte = sum;
        has_carry = is_overflow;
    }
}

/// Divides a big-endian magnitude by ten in place and returns the remainder.
///
/// The running remainder is a decimal digit, so each partial dividend is at most `9 * 256 + 255`,
/// its quotient at most 255 and its remainder at most 9: both fit the low byte of the `u16`, whose
/// high byte is always zero.
fn divide_by_ten(bytes: &mut [u8]) -> u8 {
    let mut remainder = 0_u8;
    for byte in bytes.iter_mut() {
        let dividend = u16::from_be_bytes([remainder, *byte]);
        let [_, quotient] = (dividend / 10).to_be_bytes();
        let [_, digit] = (dividend % 10).to_be_bytes();
        *byte = quotient;
        remainder = digit;
    }
    remainder
}

#[cfg(test)]
mod tests {
    use molten_preserves_core::model::signed::*;

    #[test]
    fn decimal_renders_every_width() {
        let decimal = super::decimal;
        assert_eq!(decimal(&PackedInteger::from(-5_i128)), "-5");
        assert_eq!(decimal(&PackedInteger::from(u128::MAX)), u128::MAX.to_string());
        let wide = PackedInteger::from_be_bytes(&[0x01, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]).expect("wide");
        assert_eq!(decimal(&wide), "340282366920938463463374607431768211456");
        let negative_wide = PackedInteger::from_be_bytes(&[
            0xfe, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff,
        ])
        .expect("negative wide");
        assert_eq!(decimal(&negative_wide), "-340282366920938463463374607431768211457");
    }
}
