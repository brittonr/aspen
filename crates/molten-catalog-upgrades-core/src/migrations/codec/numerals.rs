//! The decimal text of an arbitrary-width integer, as the `preserves` crate's out-of-range
//! diagnostic rendered it inside the shell's `u64` denials.

use molten_preserves_core::model::signed::*;

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

pub(crate) fn decimal(integer: &PackedInteger) -> String {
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

/// Divides the big-endian magnitude by ten in place and returns the remainder. Each partial
/// dividend is below 2560, so its quotient fits the low byte and the remainder is below ten.
fn divide_by_ten(bytes: &mut [u8]) -> u8 {
    let mut remainder = 0_u16;
    for byte in bytes.iter_mut() {
        let current = (remainder << 8) | u16::from(*byte);
        let [_, quotient] = (current / 10).to_be_bytes();
        *byte = quotient;
        remainder = current % 10;
    }
    let [_, digit] = remainder.to_be_bytes();
    digit
}
