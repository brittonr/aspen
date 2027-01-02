//! Internal domain-agnostic helpers shared across `molten-core` pure modules.

#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

const BLAKE3_REF_PREFIX: &str = "blake3:";
const BLAKE3_HEX_LEN: usize = 64;

/// Diagnostic field tag paired with a value under validation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct FieldTag(pub(crate) &'static str);

/// Borrowed label paired with a framed or validated string value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Label<'a>(pub(crate) &'a str);

/// Expected prefix for a lowercase 64-hex BLAKE3 digest string.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct DigestPrefix<'a>(pub(crate) &'a str);

/// Named `u64` actual-vs-maximum pair for bounded checks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct U64Bound {
    pub(crate) actual: u64,
    pub(crate) maximum: u64,
}

/// Named `usize` actual-vs-maximum pair for bounded checks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct UsizeBound {
    pub(crate) actual: usize,
    pub(crate) maximum: usize,
}

/// Expected vs actual `u64` generation pair for epoch/generation fencing checks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct GenerationCheck {
    pub(crate) expected: u64,
    pub(crate) actual: u64,
}

/// Scoped field writer bound to a label on [`FramedHasher`].
pub(crate) struct FramedField<'a> {
    hasher: &'a mut blake3::Hasher,
    label: &'a str,
}

impl FramedField<'_> {
    pub(crate) fn text(self, value: &str) {
        hash_framed_bytes(self.hasher, self.label, value.as_bytes());
    }
}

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

    pub(crate) fn field<'a>(&'a mut self, label: &'a str) -> FramedField<'a> {
        FramedField {
            hasher: &mut self.hasher,
            label,
        }
    }

    pub(crate) fn optional_text(&mut self, label: &str, value: Option<&str>) {
        match value {
            Some(value) => {
                self.field(label).text("some");
                self.field("optional-value").text(value);
            }
            None => self.field(label).text("none"),
        }
    }

    pub(crate) fn number(&mut self, label: &str, value: u64) {
        self.bytes(label, &value.to_le_bytes());
    }

    pub(crate) fn boolean(&mut self, label: &str, value: bool) {
        self.field(label).text(if value { "true" } else { "false" });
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
pub(crate) fn hash_framed_text(hasher: &mut blake3::Hasher, label: Label<'_>, value: &str) {
    hash_framed_bytes(hasher, label.0, value.as_bytes());
}

/// Appends a big-endian `u64` byte-length prefix followed by `value` UTF-8 bytes to `hasher`.
///
/// Returns `None` if `value.len()` exceeds `u64::MAX`.
pub(crate) fn hash_be_len_prefixed_text(hasher: &mut blake3::Hasher, value: &str) -> Option<()> {
    let len_bytes = u64::try_from(value.len()).ok()?;
    hasher.update(&len_bytes.to_be_bytes());
    hasher.update(value.as_bytes());
    Some(())
}

/// Returns whether `value` begins with `prefix` followed by 64 lowercase hexadecimal characters.
pub(crate) fn is_prefixed_blake3_hex(value: &str, prefix: DigestPrefix<'_>) -> bool {
    value.strip_prefix(prefix.0).is_some_and(|hex| {
        hex.len() == BLAKE3_HEX_LEN && hex.bytes().all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    })
}

/// Returns whether `value` is a canonical lowercase `blake3:<64 hex chars>` reference.
pub fn is_canonical_blake3_ref(value: &str) -> bool {
    is_prefixed_blake3_hex(value, DigestPrefix(BLAKE3_REF_PREFIX))
}

/// Returns whether `values` contains any duplicate item.
pub(crate) fn has_duplicates<T: Ord>(values: &[T]) -> bool {
    let mut seen = alloc::collections::BTreeSet::new();
    values.iter().any(|value| !seen.insert(value))
}
