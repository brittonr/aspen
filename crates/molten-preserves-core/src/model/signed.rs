//! Arbitrary-width signed integers in their canonical packed form.

use alloc::string::ToString;

/// Width of an `i128` in bytes.
const I128_WIDTH: usize = 16;

/// A signed integer kept as its minimal big-endian two's-complement bytes: zero is empty, and no
/// leading byte only repeats the sign of the next one. This is the exact payload of the packed
/// `0xB0` atom.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct PackedInteger(alloc::vec::Vec<u8>);

/// The integer bytes carry a redundant sign-extension byte (or a lone zero byte).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NonMinimalInteger;

impl PackedInteger {
    /// Admits only the minimal two's-complement encoding.
    pub fn from_be_bytes(bytes: &[u8]) -> Result<Self, NonMinimalInteger> {
        if is_minimal(bytes) {
            Ok(Self(bytes.to_vec()))
        } else {
            Err(NonMinimalInteger)
        }
    }

    pub fn as_be_bytes(&self) -> &[u8] {
        &self.0
    }

    pub fn is_negative(&self) -> bool {
        self.0.first().is_some_and(|byte| byte & 0x80 != 0)
    }

    pub fn to_i128(&self) -> Option<i128> {
        if self.0.len() > I128_WIDTH {
            return None;
        }
        let fill = if self.is_negative() { 0xff } else { 0x00 };
        let mut buffer = [fill; I128_WIDTH];
        buffer[usize::saturating_sub(I128_WIDTH, self.0.len())..].copy_from_slice(&self.0);
        Some(i128::from_be_bytes(buffer))
    }

    pub fn to_u128(&self) -> Option<u128> {
        if self.is_negative() {
            return None;
        }
        let magnitude = match self.0.split_first() {
            Some((0, rest)) => rest,
            Some(_) | None => self.0.as_slice(),
        };
        if magnitude.len() > I128_WIDTH {
            return None;
        }
        let mut buffer = [0; I128_WIDTH];
        buffer[usize::saturating_sub(I128_WIDTH, magnitude.len())..].copy_from_slice(magnitude);
        Some(u128::from_be_bytes(buffer))
    }

    pub fn to_u64(&self) -> Option<u64> {
        self.to_u128().and_then(|value| u64::try_from(value).ok())
    }

    /// Renders this arbitrary-width signed integer in base 10 without leading zeros.
    pub fn to_decimal_string(&self) -> alloc::string::String {
        if let Some(value) = self.to_i128() {
            return value.to_string();
        }
        if let Some(value) = self.to_u128() {
            return value.to_string();
        }
        let is_negative = self.is_negative();
        let mut magnitude = if is_negative {
            negate_twos_complement(&self.0)
        } else {
            self.0.clone()
        };
        let bound = magnitude.len().saturating_mul(3).saturating_add(1);
        let mut digits = alloc::vec::Vec::with_capacity(bound);
        while magnitude.iter().any(|byte| *byte != 0) {
            let (quotient, remainder) = divide_by_ten(&magnitude);
            debug_assert!(remainder < 10);
            magnitude = quotient;
            digits.push(char::from(u8::saturating_add(b'0', remainder)));
        }
        if is_negative {
            digits.push('-');
        }
        debug_assert!(!digits.is_empty());
        digits.iter().rev().collect()
    }
}

/// Two's-complement negation: invert every bit, then add one.
fn negate_twos_complement(bytes: &[u8]) -> alloc::vec::Vec<u8> {
    let mut out = bytes.to_vec();
    let mut has_carry = true;
    for byte in out.iter_mut().rev() {
        let (sum, is_overflow) = (!*byte).overflowing_add(u8::from(has_carry));
        *byte = sum;
        has_carry = is_overflow;
    }
    out
}

/// Divides a big-endian unsigned magnitude by ten and returns `(quotient, remainder)` (`0..10`).
fn divide_by_ten(bytes: &[u8]) -> (alloc::vec::Vec<u8>, u8) {
    let mut quotient_bytes = alloc::vec::Vec::with_capacity(bytes.len());
    let mut remainder = 0_u16;
    for &byte in bytes {
        // `remainder < 10`, so `current < 2560` and `current / 10 < 256`: the low byte is exact.
        let current = (remainder << 8) | u16::from(byte);
        let [_, quotient] = (current / 10).to_be_bytes();
        quotient_bytes.push(quotient);
        remainder = current % 10;
    }
    let [_, digit] = remainder.to_be_bytes();
    (quotient_bytes, digit)
}

impl From<i128> for PackedInteger {
    fn from(value: i128) -> Self {
        let bytes = value.to_be_bytes();
        Self(bytes[redundant_prefix_len(&bytes)..].to_vec())
    }
}

impl From<u128> for PackedInteger {
    fn from(value: u128) -> Self {
        if let Ok(signed) = i128::try_from(value) {
            return Self::from(signed);
        }
        let mut bytes = alloc::vec::Vec::with_capacity(I128_WIDTH + 1);
        bytes.push(0);
        bytes.extend_from_slice(&value.to_be_bytes());
        Self(bytes)
    }
}

struct BytePair {
    leading: u8,
    next: u8,
}

const fn is_redundant_pair(pair: BytePair) -> bool {
    let is_positive_padding = pair.leading == 0x00 && pair.next & 0x80 == 0;
    let is_negative_padding = pair.leading == 0xff && pair.next & 0x80 != 0;
    is_positive_padding || is_negative_padding
}

fn is_minimal(bytes: &[u8]) -> bool {
    match bytes {
        [] => true,
        [only] => *only != 0,
        [leading, next, ..] => !is_redundant_pair(BytePair {
            leading: *leading,
            next: *next,
        }),
    }
}

/// Leading bytes of a fixed-width big-endian integer that only repeat the sign; a zero value
/// drops every byte.
pub(crate) fn redundant_prefix_len(bytes: &[u8]) -> usize {
    let redundant = bytes
        .windows(2)
        .take_while(|pair| {
            is_redundant_pair(BytePair {
                leading: pair[0],
                next: pair[1],
            })
        })
        .count();
    if bytes[redundant..] == [0] {
        bytes.len()
    } else {
        redundant
    }
}
