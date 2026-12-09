//! Pure distributed-systems fabric contracts.
//!
//! These models contain no adapter objects or external effects. Rust values are
//! in-memory inputs to validation; the `molten` crate owns their canonical
//! Preserves projection and BLAKE3 identity.
//!
//! The crate mounts this directory as the internal `loom` module and republishes it as
//! `molten_core::fabric`.

#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
mod charter;
mod exemplar;
mod granularity;
mod privilege;
mod socket;

pub use charter::*;
pub use exemplar::*;
pub use granularity::*;
pub use privilege::*;
pub use socket::*;

pub(crate) const MAX_FABRIC_COLLECTION_ITEMS: usize = 64;
pub(crate) const MAX_FABRIC_PORTS: usize = 128;
pub(crate) const MAX_FABRIC_TEXT_CHARS: usize = 256;

const BLAKE3_REF_PREFIX: &str = "blake3:";
const BLAKE3_HEX_CHAR_COUNT: usize = 64;
const BLAKE3_REF_CHAR_COUNT: usize = BLAKE3_REF_PREFIX.len() + BLAKE3_HEX_CHAR_COUNT;

pub(crate) fn has_duplicates<T: Ord>(values: &[T]) -> bool {
    let mut seen = alloc::collections::BTreeSet::new();
    values.iter().any(|value| !seen.insert(value))
}

pub(crate) fn valid_fabric_token(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= MAX_FABRIC_TEXT_CHARS
        && value
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || matches!(character, '-' | '_' | '.' | ':'))
}

pub(crate) fn valid_blake3_ref(value: &str) -> bool {
    let Some(hex) = value.strip_prefix(BLAKE3_REF_PREFIX) else {
        return false;
    };
    value.len() == BLAKE3_REF_CHAR_COUNT && hex.chars().all(|character| matches!(character, '0'..='9' | 'a'..='f'))
}
