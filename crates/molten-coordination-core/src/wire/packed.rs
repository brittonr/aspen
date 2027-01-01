//! Integer reads over `PackedValue` with the `preserves` crate's out-of-range rendering.
//!
//! The shell's `IOValue::as_u64` returned `None` for a non-integer and `Some(Err(OutOfRange))` for
//! an integer outside `u64`, whose text is `The value <decimal> is out of range`. Readers here keep
//! both outcomes, so shell messages that embedded that text stay identical.

/// An integer outside the requested range, kept as its decimal text.
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IntegerOutOfRange {
    pub decimal: String,
}

impl core::fmt::Display for IntegerOutOfRange {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(formatter, "The value {} is out of range", self.decimal)
    }
}

impl core::error::Error for IntegerOutOfRange {}

/// `None` for a non-integer; otherwise the value as `u64` or its out-of-range denial.
pub fn as_u64(value: &molten_preserves_core::model::PackedValue) -> Option<Result<u64, IntegerOutOfRange>> {
    let molten_preserves_core::model::PackedValue::SignedInteger(integer) = value else {
        return None;
    };
    Some(integer.to_u64().ok_or_else(|| IntegerOutOfRange {
        decimal: integer_decimal(integer),
    }))
}

/// The decimal text of an arbitrary-width signed integer.
pub fn integer_decimal(integer: &molten_preserves_core::model::signed::PackedInteger) -> String {
    if let Some(value) = integer.to_i128() {
        return value.to_string();
    }
    if let Some(value) = integer.to_u128() {
        return value.to_string();
    }
    let is_negative = integer.is_negative();
    let magnitude = magnitude_bytes(integer.as_be_bytes(), is_negative);
    let digits = decimal_digits(magnitude);
    if is_negative { format!("-{digits}") } else { digits }
}

/// The big-endian magnitude of a two's-complement integer.
fn magnitude_bytes(bytes: &[u8], is_negative: bool) -> Vec<u8> {
    if !is_negative {
        return bytes.to_vec();
    }
    let mut magnitude: Vec<u8> = bytes.iter().map(|byte| !byte).collect();
    for byte in magnitude.iter_mut().rev() {
        let (next, carry) = byte.overflowing_add(1);
        *byte = next;
        if !carry {
            break;
        }
    }
    magnitude
}

/// Upper bound on the decimal digits one magnitude byte contributes (`256 < 10^3`).
const MAX_DECIMAL_DIGITS_PER_BYTE: usize = 3;
const DECIMAL_RADIX: u16 = 10;

/// Repeated division by ten over a big-endian magnitude.
fn decimal_digits(mut magnitude: Vec<u8>) -> String {
    let mut digits = Vec::with_capacity(magnitude.len().saturating_mul(MAX_DECIMAL_DIGITS_PER_BYTE));
    while magnitude.iter().any(|byte| *byte != 0) {
        digits.push(divide_by_ten(&mut magnitude));
    }
    if digits.is_empty() {
        return "0".to_owned();
    }
    digits.iter().rev().collect()
}

/// Divides a big-endian magnitude by ten in place and returns the remainder as a decimal digit.
fn divide_by_ten(magnitude: &mut [u8]) -> char {
    let mut remainder = 0_u8;
    for byte in magnitude {
        // `remainder < 10`, so `current < 2560`: the quotient and the remainder each fit one byte.
        let current = u16::from_be_bytes([remainder, *byte]);
        let [_, quotient] = (current / DECIMAL_RADIX).to_be_bytes();
        let [_, digit] = (current % DECIMAL_RADIX).to_be_bytes();
        *byte = quotient;
        remainder = digit;
    }
    char::from(u8::saturating_add(b'0', remainder))
}
