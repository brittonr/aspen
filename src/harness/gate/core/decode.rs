use super::super::*;

pub(in super::super) fn validate_tool_record(value: &Value<IoValue>) -> Result<()> {
    let value = value_to_iovalue(value);
    let tool = simple_record(&value, "tool", 2)?;
    let name = required_string(&tool[0], "gate receipt tool name")?;
    if name != "molten" {
        return Err(Failure::invalid_harness(format!("unsupported gate receipt tool {name}")));
    }
    let version = required_string(&tool[1], "gate receipt tool version")?;
    if version.is_empty() {
        return Err(Failure::invalid_harness("gate receipt tool version must not be empty"));
    }
    Ok(())
}

pub(in super::super) fn parse_artifact_refs(value: &Value<IoValue>) -> Result<Vec<(String, String)>> {
    let value = value_to_iovalue(value);
    let artifact_refs = simple_record(&value, "artifact-refs", 1)?;
    let ref_values = required_sequence(&artifact_refs[0], "gate receipt artifact refs")?;
    let mut refs = Vec::with_capacity(ref_values.len());
    for ref_value in ref_values.iter() {
        let ref_value = value_to_iovalue(ref_value);
        let artifact_ref = simple_record(&ref_value, "artifact-ref", 2)?;
        refs.push((
            required_string(&artifact_ref[0], "artifact ref kind")?,
            required_hash(&artifact_ref[1], "artifact ref value")?,
        ));
    }
    Ok(refs)
}

pub(in super::super) fn require_artifact_ref(
    refs: &[(String, String)],
    kind: crate::codec::FieldLabel<'_>,
    expected: &str,
) -> Result<()> {
    if refs.iter().any(|(actual_kind, actual_ref)| actual_kind == kind.0 && actual_ref == expected) {
        Ok(())
    } else {
        Err(Failure::invalid_harness(format!("gate receipt artifact refs missing {} ref {expected}", kind.0)))
    }
}

pub(in super::super) fn require_kinds(refs: &[(String, String)], expected: &[&str]) -> Result<()> {
    for kind in expected.iter().copied() {
        require_artifact_kind(refs, kind)?;
    }
    Ok(())
}

pub(in super::super) fn require_artifact_kind(refs: &[(String, String)], kind: &str) -> Result<()> {
    if refs.iter().any(|(actual_kind, _)| actual_kind == kind) {
        Ok(())
    } else {
        Err(Failure::invalid_harness(format!("gate receipt artifact refs missing {kind} ref")))
    }
}

pub(in super::super) fn required_record_string(
    value: &Value<IoValue>,
    label: &str,
    field: crate::codec::FieldLabel<'_>,
) -> Result<String> {
    let value = value_to_iovalue(value);
    let record = simple_record(&value, label, 1)?;
    required_string(&record[0], field.0)
}

pub(in super::super) fn required_record_hash(
    value: &Value<IoValue>,
    label: &str,
    field: crate::codec::FieldLabel<'_>,
) -> Result<String> {
    let value = value_to_iovalue(value);
    let record = simple_record(&value, label, 1)?;
    required_hash(&record[0], field.0)
}

pub(in super::super) fn required_record_optional_hash(
    value: &Value<IoValue>,
    label: &str,
    field: crate::codec::FieldLabel<'_>,
) -> Result<Option<String>> {
    let value = value_to_iovalue(value);
    let record = simple_record(&value, label, 1)?;
    let optional = value_to_iovalue(&record[0]);
    if optional.collect_simple_record("none", Some(0)).is_some() {
        Ok(None)
    } else if let Some(some) = optional.collect_simple_record("some", Some(1)) {
        required_hash(&some[0], field.0).map(Some)
    } else {
        Err(Failure::invalid_harness(format!("expected <none> or <some ref> for {}", field.0)))
    }
}

pub(in super::super) fn required_record_hash_sequence(value: &Value<IoValue>, label: &str) -> Result<Vec<String>> {
    let value = value_to_iovalue(value);
    let record = simple_record(&value, label, 1)?;
    let values = required_sequence(&record[0], label)?;
    values.iter().map(|value| required_hash(value, label)).collect()
}

pub(in super::super) fn required_record_value(value: &Value<IoValue>, label: &str) -> Result<IoValue> {
    let value = value_to_iovalue(value);
    let record = simple_record(&value, label, 1)?;
    Ok(value_to_iovalue(&record[0]))
}

pub(in super::super) fn required_record_values(value: &Value<IoValue>, label: &str) -> Result<Vec<IoValue>> {
    let value = value_to_iovalue(value);
    let record = simple_record(&value, label, 1)?;
    let values = required_sequence(&record[0], label)?;
    Ok(values.iter().map(value_to_iovalue).collect())
}

pub(in super::super) fn required_record_u64(
    value: &Value<IoValue>,
    label: &str,
    field: crate::codec::FieldLabel<'_>,
) -> Result<u64> {
    let value = value_to_iovalue(value);
    let record = simple_record(&value, label, 1)?;
    required_u64(&record[0], field.0)
}

pub(in super::super) fn required_chain_scope(value: &Value<IoValue>) -> Result<crate::lineage::ChainScope> {
    let value = value_to_iovalue(value);
    let chain = simple_record(&value, "chain", 3)?;
    Ok(crate::lineage::ChainScope::new(
        required_record_string(&chain[0], "scope", crate::codec::FieldLabel("chain scope"))?,
        required_record_string(&chain[1], "id", crate::codec::FieldLabel("chain id"))?,
        required_record_string(&chain[2], "epoch", crate::codec::FieldLabel("chain epoch"))?,
    ))
}

pub(in super::super) fn simple_record<'a>(
    value: &'a IoValue,
    label: &str,
    arity: usize,
) -> Result<Cow<'a, Record<Value<IoValue>>>> {
    crate::codec::simple_record_fields(value, label, crate::bounded::u64_from_usize(arity, "record arity")?)
}

pub(in super::super) fn required_sequence<'a>(
    value: &'a Value<IoValue>,
    field: &str,
) -> Result<Cow<'a, [Value<IoValue>]>> {
    match crate::codec::required_sequence_field(value, field)? {
        Cow::Borrowed(items) => Ok(Cow::Borrowed(items.as_slice())),
        Cow::Owned(items) => Ok(Cow::Owned(items)),
    }
}

pub(in super::super) fn required_string(value: &Value<IoValue>, field: &str) -> Result<String> {
    crate::codec::required_string_field(value, field)
}

pub(in super::super) fn required_hash(value: &Value<IoValue>, field: &str) -> Result<String> {
    let hash = required_string(value, field)?;
    crate::codec::require_content_ref_field(&hash, crate::codec::FieldLabel(field))?;
    Ok(hash)
}

pub(in super::super) fn required_u64(value: &Value<IoValue>, field: &str) -> Result<u64> {
    crate::codec::required_u64_field(value, field)
}
