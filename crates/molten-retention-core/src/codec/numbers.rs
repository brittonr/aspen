//! Decimal rendering of packed integers of any width, as the shell's `BigInt` rendered them.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
const DECIMAL_BASE: u32 = 10;
const BYTE_BASE: u32 = 256;
/// Every byte of magnitude adds fewer than three decimal digits (`256 < 10^3`).
const DIGITS_PER_BYTE: usize = 3;

/// The decimal text of a two's-complement big-endian integer.
pub fn decimal(number: &molten_preserves_core::model::signed::PackedInteger) -> String {
    if let Some(value) = number.to_i128() {
        return value.to_string();
    }
    if let Some(value) = number.to_u128() {
        return value.to_string();
    }
    let is_negative = number.is_negative();
    let magnitude = magnitude_limbs(number.as_be_bytes(), is_negative);
    let digits = decimal_digits(magnitude);
    if is_negative { format!("-{digits}") } else { digits }
}

/// The unsigned magnitude of a two's-complement big-endian integer, one base-256 limb per byte.
fn magnitude_limbs(bytes: &[u8], is_negative: bool) -> Vec<u32> {
    if !is_negative {
        return bytes.iter().map(|byte| u32::from(*byte)).collect();
    }
    let mut magnitude = bytes.iter().map(|byte| u32::from(!byte)).collect::<Vec<_>>();
    for limb in magnitude.iter_mut().rev() {
        let sum = (*limb).saturating_add(1);
        if sum < BYTE_BASE {
            *limb = sum;
            break;
        }
        *limb = 0;
    }
    magnitude
}

/// Repeated division of a big-endian base-256 magnitude by ten.
fn decimal_digits(mut magnitude: Vec<u32>) -> String {
    let mut digits = Vec::with_capacity(magnitude.len().saturating_mul(DIGITS_PER_BYTE));
    while magnitude.iter().any(|limb| *limb != 0) {
        let mut remainder = 0_u32;
        for limb in &mut magnitude {
            let accumulator = remainder.saturating_mul(BYTE_BASE).saturating_add(*limb);
            *limb = accumulator / DECIMAL_BASE;
            remainder = accumulator % DECIMAL_BASE;
        }
        digits.push(char::from_digit(remainder, DECIMAL_BASE).unwrap_or('0'));
    }
    if digits.is_empty() {
        return "0".to_string();
    }
    digits.iter().rev().collect()
}
