//! The canonical runtime value: a packed Preserves value with its canonical bytes and identity.

use molten_preserves_core::model::*;

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// A runtime value, compared and ordered by its canonical packed bytes.
// r[impl molten.runtime_spine.canonical_content_refs.runtime_values]
#[derive(Clone)]
pub struct RuntimeValue {
    value: PackedValue,
    canonical: Vec<u8>,
    value_ref: String,
}

impl RuntimeValue {
    pub fn new(value: PackedValue) -> Self {
        let canonical = molten_preserves_core::writer::encode_canonical(&value);
        let value_ref = molten_preserves_core::build::content_ref_from_bytes(&canonical);
        Self {
            value,
            canonical,
            value_ref,
        }
    }

    pub fn string(value: impl AsRef<str>) -> Self {
        Self::new(molten_preserves_core::build::string(value))
    }

    pub fn as_packed(&self) -> &PackedValue {
        &self.value
    }

    pub fn into_packed(self) -> PackedValue {
        self.value
    }

    pub fn canonical_bytes(&self) -> &[u8] {
        &self.canonical
    }

    pub fn value_ref(&self) -> &str {
        &self.value_ref
    }
}

/// `<label "text">`: a symbol-labelled single-string Preserves record.
pub fn labelled_string(label: molten_preserves_core::view::FieldLabel<'_>, value: &str) -> PackedValue {
    molten_preserves_core::build::record(label.as_str(), vec![molten_preserves_core::build::string(value)])
}

impl core::fmt::Debug for RuntimeValue {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter
            .debug_struct("RuntimeValue")
            .field("value", &self.value)
            .field("canonical_len", &self.canonical.len())
            .field("value_ref", &self.value_ref)
            .finish()
    }
}

impl PartialEq for RuntimeValue {
    fn eq(&self, other: &Self) -> bool {
        self.canonical == other.canonical
    }
}

impl Eq for RuntimeValue {}

impl PartialOrd for RuntimeValue {
    fn partial_cmp(&self, other: &Self) -> Option<core::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for RuntimeValue {
    fn cmp(&self, other: &Self) -> core::cmp::Ordering {
        self.canonical.cmp(&other.canonical)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // r[verify molten.runtime_spine.canonical_content_refs.runtime_values]
    #[test]
    fn runtime_values_compare_by_canonical_bytes_and_carry_their_ref() {
        let first = RuntimeValue::string("alpha");
        let same = RuntimeValue::new(molten_preserves_core::build::string("alpha"));
        let other = RuntimeValue::string("beta");
        assert_eq!(first, same);
        assert_ne!(first, other);
        // `"alpha"` packs as 0xb1 0x05 followed by the UTF-8 bytes.
        assert_eq!(first.canonical_bytes(), b"\xb1\x05alpha");
        assert_eq!(first.value_ref(), molten_preserves_core::build::content_ref_from_bytes(b"\xb1\x05alpha"));
    }
}
