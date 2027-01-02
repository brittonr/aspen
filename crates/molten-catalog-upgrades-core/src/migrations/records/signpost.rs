//! Name pointers: mutable metadata naming an immutable artifact, justified by a receipt.

use molten_preserves_core::build::*;
use molten_preserves_core::model::*;
use molten_preserves_core::schema::*;

use crate::failure::*;
use crate::migrations::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// A parsed name pointer; `value` is the pointer as the caller holds it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NamePointer<V = PackedValue> {
    pub name: String,
    pub pointer_kind: String,
    pub artifact_ref: String,
    pub previous_ref: Option<String>,
    pub receipt_ref: String,
    pub value: V,
}

impl<V> NamePointer<V> {
    /// The same pointer carrying `value`, its caller-side representation.
    pub fn with_value<W>(self, value: W) -> NamePointer<W> {
        NamePointer {
            name: self.name,
            pointer_kind: self.pointer_kind,
            artifact_ref: self.artifact_ref,
            previous_ref: self.previous_ref,
            receipt_ref: self.receipt_ref,
            value,
        }
    }
}

/// The pointer fields to encode.
#[derive(Debug, Clone, Copy)]
pub struct NamePointerInput<'a> {
    pub name: &'a str,
    pub pointer_kind: &'a str,
    pub artifact_ref: &'a str,
    pub previous_ref: Option<&'a str>,
    pub receipt_ref: &'a str,
}

// r[impl molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
pub fn name_pointer_value(input: &NamePointerInput<'_>) -> Result<PackedValue> {
    codec::require_non_empty(input.name, codec::FieldLabel("name pointer name"))?;
    codec::require_non_empty(input.pointer_kind, codec::FieldLabel("name pointer kind"))?;
    codec::validate_ref(input.artifact_ref, molten_preserves_core::view::FieldLabel("name pointer artifact ref"))?;
    codec::REFS.validate_optional_ref(input.previous_ref, "name pointer previous ref")?;
    codec::validate_ref(input.receipt_ref, molten_preserves_core::view::FieldLabel("name pointer receipt ref"))?;
    Ok(record("upgrade-name-pointer-v1", vec![
        string(UPGRADE_NAME_POINTER_SCHEMA),
        record("name", vec![string(input.name)]),
        record("kind", vec![string(input.pointer_kind)]),
        record("artifact", vec![string(input.artifact_ref)]),
        record("previous", vec![optional_ref_value(input.previous_ref)]),
        record("receipt", vec![string(input.receipt_ref)]),
        codec::passing_checks(&["names-are-metadata", "artifact-content-immutable"]),
    ]))
}

// r[impl molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
pub fn parse_name_pointer(value: &PackedValue) -> Result<NamePointer> {
    let fields = codec::top_record(value, "upgrade-name-pointer-v1", 7)?;
    codec::require_schema(
        &fields[0],
        UPGRADE_NAME_POINTER_SCHEMA,
        molten_preserves_core::view::FieldLabel("upgrade name pointer"),
    )?;
    let checks = codec::parse_checks(&fields[6])?;
    codec::require_check(&checks, "names-are-metadata", codec::FieldLabel("upgrade name pointer"))?;
    Ok(NamePointer {
        name: codec::record_string(&fields[1], "name")?,
        pointer_kind: codec::record_string(&fields[2], "kind")?,
        artifact_ref: codec::record_ref(&fields[3], "artifact")?,
        previous_ref: codec::record_optional_ref(&fields[4], "previous")?,
        receipt_ref: codec::record_ref(&fields[5], "receipt")?,
        value: value.clone(),
    })
}
