//! Constant-time comparison and lowercase hexadecimal encoding/decoding helpers.

const HEX_LOWER: &[u8; 16] = b"0123456789abcdef";

pub(crate) fn ct_eq_bytes(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0_u8;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

pub(crate) fn ct_eq_str(pair: [&str; 2]) -> bool {
    ct_eq_bytes(pair[0].as_bytes(), pair[1].as_bytes())
}

pub(crate) fn encode_lower_hex(bytes: &[u8]) -> alloc::string::String {
    let mut out = alloc::string::String::with_capacity(bytes.len().saturating_mul(2));
    for &byte in bytes {
        if let Some(&hi) = HEX_LOWER.get(usize::from(byte >> 4)) {
            out.push(char::from(hi));
        }
        if let Some(&lo) = HEX_LOWER.get(usize::from(byte & 0x0f)) {
            out.push(char::from(lo));
        }
    }
    out
}

pub(crate) fn decode_lower_hex_bytes(
    hex: &str,
    max_bytes: usize,
) -> core::result::Result<alloc::vec::Vec<u8>, crate::identity::SecretError> {
    let bytes = hex.as_bytes();
    if bytes.is_empty() || !bytes.len().is_multiple_of(2) || bytes.len() / 2 > max_bytes {
        return Err(crate::identity::SecretError::validation("invalid hex byte length"));
    }
    let out_len = bytes.len() / 2;
    let mut out = alloc::vec::Vec::with_capacity(out_len);
    for idx in 0..out_len {
        let hi_idx = idx.saturating_mul(2);
        let lo_idx = hi_idx.saturating_add(1);
        let hi_b = bytes
            .get(hi_idx)
            .copied()
            .ok_or_else(|| crate::identity::SecretError::validation("truncated hex input"))?;
        let lo_b = bytes
            .get(lo_idx)
            .copied()
            .ok_or_else(|| crate::identity::SecretError::validation("truncated hex input"))?;
        let hi = decode_lower_nibble(hi_b)
            .ok_or_else(|| crate::identity::SecretError::validation("invalid lowercase hex character"))?;
        let lo = decode_lower_nibble(lo_b)
            .ok_or_else(|| crate::identity::SecretError::validation("invalid lowercase hex character"))?;
        out.push((hi << 4) | lo);
    }
    debug_assert_eq!(out.len(), out_len);
    debug_assert!(out.len() <= max_bytes);
    Ok(out)
}

pub(crate) fn decode_hex_32(hex: &str) -> core::result::Result<[u8; 32], crate::identity::SecretError> {
    decode_lower_hex_32(hex, super::FieldName("cluster KEK"))
}

pub(crate) fn decode_lower_hex_32(
    hex: &str,
    label: super::FieldName<'_>,
) -> core::result::Result<[u8; 32], crate::identity::SecretError> {
    let label = label.0;
    let bytes = hex.as_bytes();
    if bytes.len() != 64 {
        return Err(crate::identity::SecretError::validation(alloc::format!(
            "{label} must be exactly 64 lowercase hex characters"
        )));
    }
    let mut out = [0_u8; 32];
    for (idx, slot) in out.iter_mut().enumerate() {
        let hi_idx = idx.saturating_mul(2);
        let lo_idx = hi_idx.saturating_add(1);
        let hi_b = bytes
            .get(hi_idx)
            .copied()
            .ok_or_else(|| crate::identity::SecretError::validation(alloc::format!("truncated hex {label}")))?;
        let lo_b = bytes
            .get(lo_idx)
            .copied()
            .ok_or_else(|| crate::identity::SecretError::validation(alloc::format!("truncated hex {label}")))?;
        let hi = decode_lower_nibble(hi_b).ok_or_else(|| {
            crate::identity::SecretError::validation(alloc::format!("invalid lowercase hex character in {label}"))
        })?;
        let lo = decode_lower_nibble(lo_b).ok_or_else(|| {
            crate::identity::SecretError::validation(alloc::format!("invalid lowercase hex character in {label}"))
        })?;
        *slot = (hi << 4) | lo;
    }
    debug_assert_eq!(bytes.len(), 64);
    debug_assert_eq!(out.len(), 32);
    Ok(out)
}

const fn decode_lower_nibble(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte.wrapping_sub(b'0')),
        b'a'..=b'f' => Some(byte.wrapping_sub(b'a').wrapping_add(10)),
        _ => None,
    }
}
