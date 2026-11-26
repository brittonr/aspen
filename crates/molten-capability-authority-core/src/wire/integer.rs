//! Decimal rendering of arbitrary-width packed integers, for the `preserves` crate's
//! `The value {decimal} is out of range` text the shell embedded in its u64 denials.

use molten_preserves_core::model::signed::*;

/// The decimal text of an arbitrary-width signed integer.
pub fn integer_decimal(integer: &PackedInteger) -> String {
    if let Some(value) = integer.to_i128() {
        return value.to_string();
    }
    if let Some(value) = integer.to_u128() {
        return value.to_string();
    }
    let is_negative = integer.is_negative();
    let mut magnitude = magnitude_bytes(integer.as_be_bytes(), is_negative);
    let mut digits = Vec::with_capacity(magnitude.len().saturating_mul(3));
    while magnitude.iter().any(|byte| *byte != 0) {
        digits.push(divide_by_ten(&mut magnitude));
    }
    if is_negative {
        digits.push(b'-');
    }
    digits.reverse();
    String::from_utf8(digits).unwrap_or_default()
}

/// The big-endian magnitude of a two's-complement integer.
fn magnitude_bytes(bytes: &[u8], is_negative: bool) -> Vec<u8> {
    if !is_negative {
        return bytes.to_vec();
    }
    let mut magnitude: Vec<u8> = bytes.iter().map(|byte| !byte).collect();
    for byte in magnitude.iter_mut().rev() {
        let (sum, is_carried) = byte.overflowing_add(1);
        *byte = sum;
        if !is_carried {
            break;
        }
    }
    magnitude
}

/// Divides a big-endian magnitude by ten in place and returns the remainder as an ASCII digit.
fn divide_by_ten(magnitude: &mut [u8]) -> u8 {
    let mut remainder = 0_u16;
    for byte in magnitude.iter_mut() {
        let current = (remainder << 8) | u16::from(*byte);
        *byte = u8::try_from(current / 10).unwrap_or(u8::MAX);
        remainder = current % 10;
    }
    b'0' + u8::try_from(remainder).unwrap_or(0)
}
