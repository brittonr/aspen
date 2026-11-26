//! Decimal rendering of packed integers of any width, as the shell's `BigInt` rendered them.

const DECIMAL_BASE: u32 = 10;
const BYTE_BASE: u32 = 256;

/// The decimal text of a two's-complement big-endian integer.
pub fn decimal(number: &molten_preserves_core::model::signed::PackedInteger) -> String {
    if let Some(value) = number.to_i128() {
        return value.to_string();
    }
    if let Some(value) = number.to_u128() {
        return value.to_string();
    }
    let is_negative = number.is_negative();
    let magnitude = magnitude_bytes(number.as_be_bytes(), is_negative);
    let digits = decimal_digits(magnitude);
    if is_negative { format!("-{digits}") } else { digits }
}

/// The unsigned magnitude of a two's-complement big-endian integer.
fn magnitude_bytes(bytes: &[u8], is_negative: bool) -> Vec<u8> {
    if !is_negative {
        return bytes.to_vec();
    }
    let mut magnitude = bytes.iter().map(|byte| !byte).collect::<Vec<_>>();
    for byte in magnitude.iter_mut().rev() {
        let (sum, is_carry) = byte.overflowing_add(1);
        *byte = sum;
        if !is_carry {
            break;
        }
    }
    magnitude
}

/// Repeated division of a big-endian magnitude by ten.
fn decimal_digits(mut magnitude: Vec<u8>) -> String {
    let mut digits = Vec::new();
    while magnitude.iter().any(|byte| *byte != 0) {
        let mut remainder = 0_u32;
        for byte in &mut magnitude {
            let accumulator = remainder * BYTE_BASE + u32::from(*byte);
            *byte = u8::try_from(accumulator / DECIMAL_BASE).unwrap_or(u8::MAX);
            remainder = accumulator % DECIMAL_BASE;
        }
        digits.push(char::from_digit(remainder, DECIMAL_BASE).unwrap_or('0'));
    }
    if digits.is_empty() {
        return "0".to_string();
    }
    digits.iter().rev().collect()
}
