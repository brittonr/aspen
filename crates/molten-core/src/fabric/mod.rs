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

pub(crate) mod internal {
    pub(crate) fn has_duplicates<T: Ord>(values: &[T]) -> bool {
        crate::shared::has_duplicates(values)
    }

    pub(crate) fn valid_blake3_ref(value: &str) -> bool {
        crate::shared::is_canonical_blake3_ref(value)
    }

    pub(crate) fn valid_fabric_token(value: &str) -> bool {
        !value.is_empty()
            && value.len() <= super::MAX_FABRIC_TEXT_CHARS
            && value
                .chars()
                .all(|character| character.is_ascii_alphanumeric() || matches!(character, '-' | '_' | '.' | ':'))
    }
}

pub(crate) use internal::*;
