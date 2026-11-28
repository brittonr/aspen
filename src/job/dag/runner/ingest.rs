//! Source stages: inline values, typed-storage values, and chunk-manifest objects, each read
//! recorded as an effect.

const TYPED_STORAGE_SOURCE_FIELD_COUNT: usize = 3;

fn required_ref(value: &super::Value<super::IoValue>, field: &str) -> super::Result<String> {
    let value = super::fields::required_string(value, field)?;
    super::fields::validate_ref(&value, field)?;
    Ok(value)
}

fn parse_optional_ref_value(value: &super::Value<super::IoValue>) -> super::Result<Option<String>> {
    if value.collect_simple_record("none", Some(0)).is_some() {
        return Ok(None);
    }
    if let Some(some) = value.collect_simple_record("some", Some(1)) {
        return required_ref(&some[0], "optional ref").map(Some);
    }
    required_ref(value, "optional ref").map(Some)
}

/// The payload of a stage's `<source payload>` config.
fn source_payload(node: &super::JobNode) -> super::Result<super::IoValue> {
    let source = super::fields::simple_record(&node.config, "source", 1)?;
    Ok(crate::preserves_rail::value_to_iovalue(&source[0]))
}

/// The values of an inline `<values [...]>` or `<value v>` payload; `None` for any other payload.
fn inline_values(payload: &super::IoValue) -> Option<super::Result<Vec<super::IoValue>>> {
    if let Some(values) = payload.collect_simple_record("values", Some(1)) {
        return Some(super::fields::sequence_items(&values[0], "source values"));
    }
    let value = payload.collect_simple_record("value", Some(1))?;
    Some(Ok(vec![crate::preserves_rail::value_to_iovalue(&value[0])]))
}

/// The manifest ref of a `<chunk-manifest ref>` payload; `None` for any other payload.
fn chunk_manifest_ref(payload: &super::IoValue) -> Option<super::Result<String>> {
    let chunk = payload.collect_simple_record("chunk-manifest", Some(1))?;
    Some(required_ref(&chunk[0], "source chunk manifest ref"))
}

/// The values of a read chunk object: its items when it is a sequence, else the object itself.
fn chunk_values(
    read: &crate::chunk_store::ChunkRead,
    effects: &mut impl crate::bounded::VecSink<String>,
) -> super::Result<Vec<super::IoValue>> {
    effects.push_item(crate::preserves_rail::canonical_hash(&read.receipt_value)?);
    let value = crate::preserves_rail::parse_canonical_bytes(&read.bytes)?;
    let Some(items) = value.collect_sequence() else {
        return Ok(vec![value]);
    };
    super::fields::ensure_count_at_most(items.len(), super::fields::MAX_JOB_STAGE_VALUES, "source chunk values")?;
    let mut output = Vec::with_capacity(items.len());
    for item in items.iter() {
        super::fields::push_bounded(
            &mut output,
            crate::preserves_rail::value_to_iovalue(item),
            super::fields::MAX_JOB_STAGE_VALUES,
            "source chunk values",
        )?;
    }
    Ok(output)
}

fn typed_storage_values(
    typed: &super::Record<super::Value<super::IoValue>>,
    options: &super::JobRunOptions<'_>,
    effects: &mut impl crate::bounded::VecSink<String>,
) -> super::Result<Vec<super::IoValue>> {
    let namespace = super::fields::required_string(&typed[0], "source typed storage namespace")?;
    let key = super::fields::required_string(&typed[1], "source typed storage key")?;
    let schema_ref = parse_optional_ref_value(&typed[2])?;
    let admission = crate::typed_storage::Admission::local_fixture(&format!("job:{namespace}:{key}"));
    let get =
        crate::typed_storage::get_value(options.storage_root, &namespace, &key, schema_ref.as_deref(), &admission)?;
    effects.push_item(crate::preserves_rail::canonical_hash(&get.receipt_value)?);
    Ok(vec![get.value])
}

pub(super) fn execute_source(
    node: &super::JobNode,
    options: &super::JobRunOptions<'_>,
    effects: &mut impl crate::bounded::VecSink<String>,
) -> super::Result<Vec<super::IoValue>> {
    let payload = source_payload(node)?;
    if let Some(values) = inline_values(&payload) {
        return values;
    }
    if let Some(typed) = payload.collect_simple_record("typed-storage", Some(TYPED_STORAGE_SOURCE_FIELD_COUNT)) {
        return typed_storage_values(&typed, options, effects);
    }
    if let Some(manifest_ref) = chunk_manifest_ref(&payload) {
        let read = crate::chunk_store::read_object(options.chunk_root, &manifest_ref?)?;
        return chunk_values(&read, effects);
    }
    Err(super::MoltenError::invalid_harness(
        "unsupported source config; expected <source <values [...]>>, <source <value ...>>, <source <typed-storage ...>>, or <source <chunk-manifest ...>>",
    ))
}

pub(super) fn execute_source_with_capabilities(
    node: &super::JobNode,
    options: &super::pipeline::CapabilityJobRunOptions<'_>,
    effects: &mut impl crate::bounded::VecSink<String>,
) -> super::Result<Vec<super::IoValue>> {
    let payload = source_payload(node)?;
    if let Some(values) = inline_values(&payload) {
        return values;
    }
    if payload.collect_simple_record("typed-storage", Some(TYPED_STORAGE_SOURCE_FIELD_COUNT)).is_some() {
        return Err(super::MoltenError::invalid_harness(
            "typed-storage job sources require a capability-aware typed storage adapter",
        ));
    }
    if let Some(manifest_ref) = chunk_manifest_ref(&payload) {
        let read = crate::chunk_store::read_object_with_root(options.chunk_root, &manifest_ref?)?;
        return chunk_values(&read, effects);
    }
    Err(super::MoltenError::invalid_harness(
        "unsupported source config; expected inline values or a chunk manifest under capability-rooted node execution",
    ))
}
