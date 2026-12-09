//! Decimal rendering of arbitrary-width packed integers, for the `preserves` crate's
//! `The value {decimal} is out of range` text the shell embedded in its u64 denials.

use molten_preserves_core::model::signed::*;

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// ASCII decimal digits, indexed by digit value.
const DIGITS: &[u8; 10] = b"0123456789";

/// The decimal text of an arbitrary-width signed integer.
pub fn integer_decimal(integer: &PackedInteger) -> String {
    if let Some(value) = integer.to_i128() {
        return value.to_string();
    }
    if let Some(value) = integer.to_u128() {
        return value.to_string();
    }
    let is_negative = integer.is_negative();
    let mut magnitude = magnitude_limbs(integer.as_be_bytes(), is_negative);
    let mut digits = Vec::with_capacity(magnitude.len().saturating_mul(3).saturating_add(1));
    while magnitude.iter().any(|limb| *limb != 0) {
        digits.push(divide_by_ten(&mut magnitude));
    }
    if is_negative {
        digits.push('-');
    }
    digits.iter().rev().collect()
}

/// The big-endian magnitude of a two's-complement integer, one byte per `u16` limb so that
/// dividing by ten never has to narrow an intermediate value.
fn magnitude_limbs(bytes: &[u8], is_negative: bool) -> Vec<u16> {
    if !is_negative {
        return bytes.iter().map(|byte| u16::from(*byte)).collect();
    }
    let mut magnitude: Vec<u8> = bytes.iter().map(|byte| !byte).collect();
    for byte in magnitude.iter_mut().rev() {
        let (sum, is_carried) = byte.overflowing_add(1);
        *byte = sum;
        if !is_carried {
            break;
        }
    }
    magnitude.into_iter().map(u16::from).collect()
}

/// Divides a big-endian magnitude by ten in place and returns the remainder's decimal digit.
///
/// Each limb holds one byte and the running remainder stays below ten, so every quotient limb
/// stays below 256 and the remainder indexes [`DIGITS`].
fn divide_by_ten(magnitude: &mut [u16]) -> char {
    let mut remainder = 0_u16;
    for limb in magnitude.iter_mut() {
        let current = (remainder << 8) | *limb;
        *limb = current / 10;
        remainder = current % 10;
    }
    char::from(DIGITS[usize::from(remainder)])
}
