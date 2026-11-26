//! Deterministic canonical references for kernel tests.

/// The canonical `blake3:` reference of `label`'s bytes.
pub(crate) fn test_ref(label: &str) -> String {
    molten_preserves_core::identity::ContentRef::of_bytes(label.as_bytes()).into_string()
}

pub(crate) fn test_refs(label: &str) -> Vec<String> {
    vec![test_ref(label)]
}
