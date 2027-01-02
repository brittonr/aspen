//! Reference indexes: the pins, retained dependencies, tombstones, and remote copies of an object.

use molten_preserves_core::model::*;

use crate::codec::reader::*;
use crate::codec::shapes::*;
use crate::guard::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
use crate::vocab::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReferenceIndexInput {
    pub object_ref: String,
    pub object_kind: String,
    pub pin_refs: Vec<String>,
    pub retained_refs: Vec<String>,
    pub tombstone_refs: Vec<String>,
    pub remote_refs: Vec<String>,
    pub is_complete: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReferenceIndex {
    pub index_ref: String,
    pub object_ref: String,
    pub object_kind: String,
    pub pin_refs: Vec<String>,
    pub retained_refs: Vec<String>,
    pub tombstone_refs: Vec<String>,
    pub remote_refs: Vec<String>,
    pub is_complete: bool,
    pub value: PackedValue,
}

/// The object an index is read for, with the caller's retained and remote references.
#[derive(Debug, Clone, Copy)]
pub struct IndexQuery<'a> {
    pub object_ref: &'a str,
    pub object_kind: &'a str,
    pub retained_refs: &'a [String],
    pub remote_refs: &'a [String],
    pub is_complete: bool,
}

type StoreResult<T, S> = crate::failure::Result<T, crate::failure::PortError<<S as crate::port::Store>::Error>>;

// r[impl molten.resources.no_std_retention_and_resources_kernels]
pub fn reference_index_value(input: &ReferenceIndexInput) -> crate::failure::Result<PackedValue> {
    validate_index_input(input)?;
    debug_assert!(!input.object_ref.is_empty());
    debug_assert!(!input.object_kind.is_empty());
    Ok(molten_preserves_core::build::record("retention-reference-index-v1", vec![
        molten_preserves_core::build::string(molten_preserves_core::schema::RETENTION_REFERENCE_INDEX_SCHEMA),
        object_value(crate::codec::shapes::ObjectIdentity {
            object_ref: &input.object_ref,
            object_kind: &input.object_kind,
        }),
        tagged_texts("pins", &input.pin_refs),
        tagged_texts("retained", &input.retained_refs),
        tagged_texts("tombstones", &input.tombstone_refs),
        tagged_texts("remote", &input.remote_refs),
        tagged_text(
            molten_preserves_core::view::FieldLabel("proof"),
            if input.is_complete { "complete" } else { "incomplete" },
        ),
        crate::codec::shapes::checks_value(&[
            ("active-pins-indexed", "pass"),
            ("receipt-dependencies-indexed", "pass"),
            ("mutable-name-not-gc-proof", "pass"),
            ("remote-cache-considered", pass_or_deny(input.is_complete)),
        ]),
    ]))
}

// r[impl molten.resources.no_std_retention_and_resources_kernels]
pub fn parse_reference_index(value: &PackedValue) -> crate::failure::Result<ReferenceIndex> {
    let message = "expected <retention-reference-index-v1 ...>";
    let [schema, object, pins, retained, tombstones, remote, proof, checks] =
        expect_fields(value, molten_preserves_core::view::FieldLabel("retention-reference-index-v1"), 8, message)?
    else {
        return Err(crate::failure::KernelError::invalid_harness(message));
    };
    require_schema(
        schema,
        molten_preserves_core::schema::RETENTION_REFERENCE_INDEX_SCHEMA,
        molten_preserves_core::view::FieldLabel("retention reference index schema"),
    )?;
    let (object_ref, object_kind) = parse_object_value(object)?;
    let pin_refs = record_ref_sequence(pins, "pins")?;
    let retained_refs = record_ref_sequence(retained, "retained")?;
    let tombstone_refs = record_ref_sequence(tombstones, "tombstones")?;
    let remote_refs = record_ref_sequence(remote, "remote")?;
    let proof = record_string(proof, "proof")?;
    require_check(
        &parse_checks(checks)?,
        "mutable-name-not-gc-proof",
        molten_preserves_core::view::FieldLabel("retention reference index"),
    )?;
    debug_assert!(!object_ref.is_empty());
    debug_assert!(!object_kind.is_empty());
    Ok(ReferenceIndex {
        index_ref: molten_preserves_core::build::canonical_hash(value),
        object_ref,
        object_kind,
        pin_refs,
        retained_refs,
        tombstone_refs,
        remote_refs,
        is_complete: proof == "complete",
        value: value.clone(),
    })
}

/// The index of `query.object_ref` over the stored pins and tombstones.
// r[impl molten.resources.no_std_retention_and_resources_kernels]
pub fn reference_index_for_object<S: crate::port::Store + ?Sized>(
    store: &S,
    query: &IndexQuery<'_>,
) -> StoreResult<ReferenceIndex, S> {
    let pins = pins_for_object(store, query.object_ref)?;
    let mut pin_refs = Vec::with_capacity(pins.len());
    for pin in &pins {
        push_bounded(&mut pin_refs, pin.pin_ref.clone(), MAX_REFS, "retention index pin refs")?;
    }
    let tombstone_refs = tombstone_refs_for_object(store, query.object_ref)?;
    let value = reference_index_value(&ReferenceIndexInput {
        object_ref: query.object_ref.to_string(),
        object_kind: query.object_kind.to_string(),
        pin_refs,
        retained_refs: query.retained_refs.to_vec(),
        tombstone_refs,
        remote_refs: query.remote_refs.to_vec(),
        is_complete: query.is_complete,
    })?;
    Ok(parse_reference_index(&value)?)
}

/// Every stored pin of `object_ref`, ordered by pin reference.
// r[impl molten.resources.no_std_retention_and_resources_kernels]
pub fn pins_for_object<S: crate::port::Store + ?Sized>(
    store: &S,
    object_ref: &str,
) -> StoreResult<Vec<crate::holds::anchor::Pin>, S> {
    let mut pins = Vec::new();
    crate::port::scan(store, crate::port::Directory::Pins, |value| {
        let pin = crate::holds::anchor::parse_pin(value)?;
        if pin.object_ref == object_ref {
            push_bounded(&mut pins, pin, MAX_REFS, "retention pins")?;
        }
        Ok(())
    })?;
    pins.sort_by(|left, right| left.pin_ref.cmp(&right.pin_ref));
    Ok(pins)
}

/// The sorted references of every stored tombstone of `object_ref`.
// r[impl molten.resources.no_std_retention_and_resources_kernels]
pub fn tombstone_refs_for_object<S: crate::port::Store + ?Sized>(
    store: &S,
    object_ref: &str,
) -> StoreResult<Vec<String>, S> {
    let mut refs = Vec::new();
    crate::port::scan(store, crate::port::Directory::Tombstones, |value| {
        let tombstone = crate::holds::verdict::parse_tombstone(value)?;
        if tombstone.object_ref == object_ref {
            push_bounded(&mut refs, tombstone.tombstone_ref, MAX_REFS, "retention tombstone refs")?;
        }
        Ok(())
    })?;
    refs.sort();
    Ok(refs)
}

fn validate_index_input(input: &ReferenceIndexInput) -> crate::failure::Result<()> {
    require_ref(&input.object_ref, molten_preserves_core::view::FieldLabel("retention index object ref"))?;
    validate_name(&input.object_kind, molten_preserves_core::view::FieldLabel("retention index object kind"))?;
    validate_refs(&input.pin_refs, "retention index pin ref")?;
    validate_refs(&input.retained_refs, "retention index retained ref")?;
    validate_refs(&input.tombstone_refs, "retention index tombstone ref")?;
    validate_refs(&input.remote_refs, "retention index remote ref")?;
    Ok(())
}
