//! Default sensitive field names, value prefixes, and byte helpers for redaction scrubbing.

#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

pub(super) const DEFAULT_SENSITIVE_FIELDS: &[&str] = &[
    "api_key",
    "apikey",
    "auth",
    "authorization",
    "bearer",
    "cookie",
    "credential",
    "credentials",
    "ed25519_key",
    "ed25519_secret",
    "iroh_ticket",
    "passphrase",
    "password",
    "private_key",
    "secret",
    "secret_key",
    "signing_key",
    "token",
    "ucan",
    "ucan_bytes",
    "ucan_token",
];

pub(super) const DEFAULT_SENSITIVE_PREFIXES: &[&str] = &[
    "secret:",
    "token:",
    "bearer ",
    "ucan:",
    "iroh-ticket:",
    "ed25519-sk:",
    "nsec1",
    "eyj",
];

pub(super) const DEFAULT_SENSITIVE_SUBSTRINGS: &[&str] = &[
    "-----begin private key",
    "-----begin openssh private key",
    "-----begin ed25519 private key",
    "-----begin rsa private key",
];

const HEX_DIGITS: &[u8; 16] = b"0123456789abcdef";

pub(super) fn at_or_above_u32(len: usize, maximum: u32) -> bool {
    match u32::try_from(len) {
        Ok(actual) => actual >= maximum,
        Err(_) => true,
    }
}

pub(super) fn contains_any_secret(value: &str, secrets: &[&[u8]]) -> bool {
    let lower_value = value.to_ascii_lowercase();
    for secret in secrets {
        if secret.is_empty() {
            continue;
        }
        if let Ok(secret_text) = core::str::from_utf8(secret)
            && !secret_text.is_empty()
            && value.contains(secret_text)
        {
            return true;
        }
        let hex_secret = encode_lower_hex(secret);
        if lower_value.contains(&hex_secret) {
            return true;
        }
    }
    false
}

fn encode_lower_hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().saturating_mul(2));
    for &byte in bytes {
        out.push(char::from(HEX_DIGITS[usize::from(byte >> 4)]));
        out.push(char::from(HEX_DIGITS[usize::from(byte & 0x0f)]));
    }
    out
}
