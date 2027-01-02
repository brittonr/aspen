//! Value builders shared by every artifact encoder.

use molten_preserves_core::model::*;

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// Object `(ref, kind)` pair encoded by [`object_value`].
#[derive(Clone, Copy, Debug)]
pub struct ObjectIdentity<'a> {
    pub object_ref: &'a str,
    pub object_kind: &'a str,
}

/// `<object "blake3:..." "kind">`.
pub fn object_value(object: ObjectIdentity<'_>) -> PackedValue {
    molten_preserves_core::build::record("object", vec![
        molten_preserves_core::build::string(object.object_ref),
        molten_preserves_core::build::string(object.object_kind),
    ])
}

/// `<label value>`.
pub fn tagged(label: &str, value: PackedValue) -> PackedValue {
    molten_preserves_core::build::record(label, vec![value])
}

/// `<label "text">`.
pub fn tagged_text(label: molten_preserves_core::view::FieldLabel<'_>, text: &str) -> PackedValue {
    tagged(label.as_str(), molten_preserves_core::build::string(text))
}

/// `<label ["text" ...]>`.
pub fn tagged_texts(label: &str, values: &[String]) -> PackedValue {
    tagged(label, strings_sequence(values))
}

/// `<label <none>>` or `<label <some "blake3:...">>`.
pub fn tagged_optional_ref(label: &str, reference: Option<&str>) -> PackedValue {
    tagged(label, molten_preserves_core::build::optional_ref_value(reference))
}

/// `<none>` or `<some n>`.
pub fn optional_u64_value(value: Option<u64>) -> PackedValue {
    match value {
        None => molten_preserves_core::build::record("none", Vec::new()),
        Some(number) => tagged("some", molten_preserves_core::build::u64_value(number)),
    }
}

/// `<none>` or `<some "text">`.
pub fn optional_string_value(value: Option<&str>) -> PackedValue {
    match value {
        None => molten_preserves_core::build::record("none", Vec::new()),
        Some(text) => tagged_text(molten_preserves_core::view::FieldLabel("some"), text),
    }
}

/// `["text" ...]`.
pub fn strings_sequence(values: &[String]) -> PackedValue {
    molten_preserves_core::build::refs_sequence(values)
}

/// `<checks [<check name status> ...]>`.
pub fn checks_value(checks: &[(&str, &str)]) -> PackedValue {
    molten_preserves_core::build::checks_value(checks)
}
