//! Source stages: inline values, typed-storage values, and chunk-manifest objects, each read
//! recorded as an effect.

const TYPED_STORAGE_SOURCE_FIELD_COUNT: usize = 3;

fn required_ref(value: &super::super::Value<super::super::IoValue>, field: &str) -> super::super::Result<String> {
    let value = super::super::bridge::fields::required_string(value, field)?;
    super::super::bridge::fields::validate_ref(&value, crate::codec::FieldLabel(field))?;
    Ok(value)
}

fn parse_optional_ref_value(
    value: &super::super::Value<super::super::IoValue>,
) -> super::super::Result<Option<String>> {
    if value.collect_simple_record("none", Some(0)).is_some() {
        return Ok(None);
    }
    if let Some(some) = value.collect_simple_record("some", Some(1)) {
        return required_ref(&some[0], "optional ref").map(Some);
    }
    required_ref(value, "optional ref").map(Some)
}

/// The payload of a stage's `<source payload>` config.
fn source_payload(node: &super::super::JobNode) -> super::super::Result<super::super::IoValue> {
    let source = super::super::bridge::fields::simple_record(&node.config, "source", 1)?;
    Ok(crate::codec::value_to_iovalue(&source[0]))
}

/// The values of an inline `<values [...]>` or `<value v>` payload; `None` for any other payload.
fn inline_values(payload: &super::super::IoValue) -> Option<super::super::Result<Vec<super::super::IoValue>>> {
    if let Some(values) = payload.collect_simple_record("values", Some(1)) {
        return Some(super::super::bridge::fields::sequence_items(&values[0], "source values"));
    }
    let value = payload.collect_simple_record("value", Some(1))?;
    Some(Ok(vec![crate::codec::value_to_iovalue(&value[0])]))
}

/// The manifest ref of a `<chunk-manifest ref>` payload; `None` for any other payload.
fn chunk_manifest_ref(payload: &super::super::IoValue) -> Option<super::super::Result<String>> {
    let chunk = payload.collect_simple_record("chunk-manifest", Some(1))?;
    Some(required_ref(&chunk[0], "source chunk manifest ref"))
}

/// The values of a read chunk object: its items when it is a sequence, else the object itself.
fn chunk_values(
    read: &crate::blocks::ChunkRead,
    effects: &mut impl crate::bounded::VecSink<String>,
) -> super::super::Result<Vec<super::super::IoValue>> {
    effects.push_item(crate::codec::canonical_hash(&read.receipt_value)?);
    let value = crate::codec::parse_canonical_bytes(&read.bytes)?;
    let Some(items) = value.collect_sequence() else {
        return Ok(vec![value]);
    };
    super::super::bridge::fields::ensure_count_at_most(
        items.len(),
        super::super::bridge::fields::CountLimit(super::super::bridge::fields::MAX_JOB_STAGE_VALUES),
        "source chunk values",
    )?;
    let mut output = Vec::with_capacity(items.len());
    for item in items.iter() {
        super::super::bridge::fields::push_bounded(
            &mut output,
            crate::codec::value_to_iovalue(item),
            super::super::bridge::fields::MAX_JOB_STAGE_VALUES,
            "source chunk values",
        )?;
    }
    debug_assert_eq!(output.len(), items.len());
    debug_assert!(effects.item_count() > 0);
    Ok(output)
}

fn typed_storage_values(
    typed: &super::super::Record<super::super::Value<super::super::IoValue>>,
    options: &super::super::JobRunOptions<'_>,
    effects: &mut impl crate::bounded::VecSink<String>,
) -> super::super::Result<Vec<super::super::IoValue>> {
    let namespace = super::super::bridge::fields::required_string(&typed[0], "source typed storage namespace")?;
    let key = super::super::bridge::fields::required_string(&typed[1], "source typed storage key")?;
    let schema_ref = parse_optional_ref_value(&typed[2])?;
    let admission = crate::cells::Admission::local_fixture(&format!("job:{namespace}:{key}"));
    let get = crate::cells::get_value(crate::cells::GetValueInput {
        root: options.storage_root,
        namespace: &namespace,
        key: &key,
        expected_schema_ref: schema_ref.as_deref(),
        admission: &admission,
    })?;
    effects.push_item(crate::codec::canonical_hash(&get.receipt_value)?);
    Ok(vec![get.value])
}

pub(in super::super) fn execute_source(
    node: &super::super::JobNode,
    options: &super::super::JobRunOptions<'_>,
    effects: &mut impl crate::bounded::VecSink<String>,
) -> super::super::Result<Vec<super::super::IoValue>> {
    let payload = source_payload(node)?;
    if let Some(values) = inline_values(&payload) {
        return values;
    }
    if let Some(typed) = payload.collect_simple_record("typed-storage", Some(TYPED_STORAGE_SOURCE_FIELD_COUNT)) {
        return typed_storage_values(&typed, options, effects);
    }
    if let Some(manifest_ref) = chunk_manifest_ref(&payload) {
        let read = crate::blocks::read_object(options.chunk_root, &manifest_ref?)?;
        return chunk_values(&read, effects);
    }
    Err(super::super::Failure::invalid_harness(
        "unsupported source config; expected <source <values [...]>>, <source <value ...>>, <source <typed-storage ...>>, or <source <chunk-manifest ...>>",
    ))
}

pub(in super::super) fn execute_source_with_capabilities(
    node: &super::super::JobNode,
    options: &super::super::runner::pipeline::CapabilityJobRunOptions<'_>,
    effects: &mut impl crate::bounded::VecSink<String>,
) -> super::super::Result<Vec<super::super::IoValue>> {
    let payload = source_payload(node)?;
    if let Some(values) = inline_values(&payload) {
        return values;
    }
    if payload.collect_simple_record("typed-storage", Some(TYPED_STORAGE_SOURCE_FIELD_COUNT)).is_some() {
        return Err(super::super::Failure::invalid_harness(
            "typed-storage job sources require a capability-aware typed storage adapter",
        ));
    }
    if let Some(manifest_ref) = chunk_manifest_ref(&payload) {
        let read = crate::blocks::read_object_with_root(options.chunk_root, &manifest_ref?)?;
        return chunk_values(&read, effects);
    }
    Err(super::super::Failure::invalid_harness(
        "unsupported source config; expected inline values or a chunk manifest under capability-rooted node execution",
    ))
}
