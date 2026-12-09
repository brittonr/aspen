//! Unsigned integer fields, refused with the shell's `u64` text.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
type PackedValue = molten_preserves_core::model::PackedValue;
use crate::denial::*;

type PackedInteger = molten_preserves_core::model::signed::PackedInteger;

const DECIMAL_RADIX: u16 = 10;
const BYTE_RADIX: u16 = 256;
const DECIMAL_DIGITS: [char; 10] = ['0', '1', '2', '3', '4', '5', '6', '7', '8', '9'];

/// The `u64` a value carries: `expected u64 for {field}`, or `u64 out of range for {field}: The
/// value {n} is out of range` for an integer outside `0..=u64::MAX`, as the shell rendered it.
pub(crate) fn required_u64_value(value: &PackedValue, field: &str) -> Result<u64> {
    let PackedValue::SignedInteger(integer) = value else {
        return Err(JobDagError::rejected(format!("expected u64 for {field}")));
    };
    integer.to_u64().ok_or_else(|| {
        JobDagError::rejected(format!(
            "u64 out of range for {field}: The value {} is out of range",
            decimal_text(integer)
        ))
    })
}

/// The signed decimal text of `integer`, as the shell's big-integer rendering printed it.
fn decimal_text(integer: &PackedInteger) -> String {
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
        *limb += 1;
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
        digits.push(DECIMAL_DIGITS[usize::from(divide_by_ten(&mut magnitude))]);
    }
    digits.iter().rev().collect()
}

/// Divide the base-256 `magnitude` by ten in place, returning the remainder.
fn divide_by_ten(magnitude: &mut [u16]) -> u16 {
    let mut remainder = 0;
    for limb in magnitude.iter_mut() {
        let current = remainder * BYTE_RADIX + *limb;
        *limb = current / DECIMAL_RADIX;
        remainder = current % DECIMAL_RADIX;
    }
    remainder
}
