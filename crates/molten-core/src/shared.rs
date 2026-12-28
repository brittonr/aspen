//! Internal domain-agnostic helpers shared across `molten-core` pure modules.

#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

const BLAKE3_REF_PREFIX: &str = "blake3:";
const BLAKE3_HEX_LEN: usize = 64;

/// Length-prefixed BLAKE3 key-derivation hasher for canonical domain identities.
pub(crate) struct FramedHasher {
    hasher: blake3::Hasher,
}

impl FramedHasher {
    pub(crate) fn new(domain: &'static str) -> Self {
        Self {
            hasher: blake3::Hasher::new_derive_key(domain),
        }
    }

    pub(crate) fn text(&mut self, label: &str, value: &str) {
        self.bytes(label, value.as_bytes());
    }

    pub(crate) fn optional_text(&mut self, label: &str, value: Option<&str>) {
        match value {
            Some(value) => {
                self.text(label, "some");
                self.text("optional-value", value);
            }
            None => self.text(label, "none"),
        }
    }

    pub(crate) fn number(&mut self, label: &str, value: u64) {
        self.bytes(label, &value.to_le_bytes());
    }

    pub(crate) fn boolean(&mut self, label: &str, value: bool) {
        self.text(label, if value { "true" } else { "false" });
    }

    fn bytes(&mut self, label: &str, value: &[u8]) {
        hash_framed_bytes(&mut self.hasher, label, value);
    }

    pub(crate) fn finish(self) -> String {
        format!("blake3:{}", self.hasher.finalize().to_hex())
    }
}

/// Appends length-prefixed `label` and `value` bytes to `hasher`.
pub(crate) fn hash_framed_bytes(hasher: &mut blake3::Hasher, label: &str, value: &[u8]) {
    hasher.update(label.len().to_string().as_bytes());
    hasher.update(b":");
    hasher.update(label.as_bytes());
    hasher.update(value.len().to_string().as_bytes());
    hasher.update(b":");
    hasher.update(value);
}

/// Appends length-prefixed `label` and `value` UTF-8 bytes to `hasher`.
pub(crate) fn hash_framed_text(hasher: &mut blake3::Hasher, label: &str, value: &str) {
    hash_framed_bytes(hasher, label, value.as_bytes());
}

/// Returns whether `value` is a canonical lowercase `blake3:<64 hex chars>` reference.
pub fn is_canonical_blake3_ref(value: &str) -> bool {
    value.strip_prefix(BLAKE3_REF_PREFIX).is_some_and(|hex| {
        hex.len() == BLAKE3_HEX_LEN && hex.bytes().all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    })
}

/// Returns whether `values` contains any duplicate item.
pub(crate) fn has_duplicates<T: Ord>(values: &[T]) -> bool {
    let mut seen = alloc::collections::BTreeSet::new();
    values.iter().any(|value| !seen.insert(value))
}
