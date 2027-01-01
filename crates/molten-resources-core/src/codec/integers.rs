//! Decimal text of an arbitrary-width integer, for out-of-range refusals.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
type PackedInteger = molten_preserves_core::model::signed::PackedInteger;

const DECIMAL_RADIX: u16 = 10;
const BYTE_RADIX: u16 = 256;
const DECIMAL_DIGITS: [char; 10] = ['0', '1', '2', '3', '4', '5', '6', '7', '8', '9'];

/// The signed decimal text of `integer`, as the shell's big-integer rendering printed it.
pub(crate) fn decimal_text(integer: &PackedInteger) -> String {
    if let Some(value) = integer.to_i128() {
        return value.to_string();
    }
    if let Some(value) = integer.to_u128() {
        return value.to_string();
    }
    let bytes = integer.as_be_bytes();
    if integer.is_negative() {
        return format!("-{}", magnitude_digits(negated(bytes)));
    }
    magnitude_digits(bytes.iter().map(|byte| u16::from(*byte)).collect())
}

/// The magnitude of the negative two's-complement big-endian `bytes`, one byte per limb.
fn negated(bytes: &[u8]) -> Vec<u16> {
    let mut magnitude: Vec<u16> = bytes.iter().map(|byte| u16::from(!byte)).collect();
    for limb in magnitude.iter_mut().rev() {
        *limb = (*limb).saturating_add(1);
        if *limb < BYTE_RADIX {
            break;
        }
        *limb = 0;
    }
    magnitude
}

/// Decimal digits of the unsigned big-endian base-256 `magnitude`, by repeated division by ten.
fn magnitude_digits(mut magnitude: Vec<u16>) -> String {
    let mut digits = Vec::with_capacity(magnitude.len().saturating_mul(3));
    while magnitude.iter().any(|limb| *limb != 0) {
        let (quotient, remainder) = divide_by_ten(&magnitude);
        magnitude = quotient;
        digits.push(DECIMAL_DIGITS[usize::from(remainder)]);
    }
    digits.iter().rev().collect()
}

/// Divide the base-256 `magnitude` by ten, returning `(quotient, remainder)`.
fn divide_by_ten(magnitude: &[u16]) -> (Vec<u16>, u16) {
    let mut quotient = Vec::with_capacity(magnitude.len());
    let mut remainder = 0_u16;
    for &limb in magnitude {
        let current = remainder.saturating_mul(BYTE_RADIX).saturating_add(limb);
        quotient.push(current / DECIMAL_RADIX);
        remainder = current % DECIMAL_RADIX;
    }
    (quotient, remainder)
}
