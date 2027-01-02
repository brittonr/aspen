use molten_preserves_core::bounded::Count;

use super::*;

pub(super) fn validate_refs(refs: &[String], field: &str) -> Result<()> {
    molten_preserves_shell::validate_content_ref_fields(refs, field)
}

pub(super) fn require_non_empty_refs(refs: &[String], field: &str) -> Result<()> {
    if refs.is_empty() {
        return Err(Failure::invalid_harness(format!("{field} must not be empty")));
    }
    validate_refs(refs, field)
}

pub(super) const fn lbl(text: &str) -> molten_preserves_shell::FieldLabel<'_> {
    molten_preserves_shell::FieldLabel(text)
}

#[derive(Clone, Copy)]
pub(super) struct KeySlot<'a> {
    pub(super) namespace: &'a str,
    pub(super) key: &'a str,
}

#[derive(Clone, Copy)]
pub(super) struct LocalRefTag<'a> {
    pub(super) kind: &'a str,
    pub(super) label: &'a str,
}

pub(super) fn require_ref(reference: &str, field: molten_preserves_shell::FieldLabel<'_>) -> Result<()> {
    molten_preserves_shell::require_content_ref_field(reference, field)
}

pub(super) fn required_ref(value: &Value<IoValue>, field: &str) -> Result<String> {
    let reference = required_string(value, field)?;
    require_ref(&reference, molten_preserves_shell::FieldLabel(field))?;
    Ok(reference)
}

pub(super) fn checks_value(checks: &[&str]) -> IoValue {
    molten_preserves_shell::passing_checks_value(checks)
}

pub(super) fn checks_record(checks: Vec<(&str, &str)>) -> IoValue {
    molten_preserves_shell::checks_value(&checks)
}

pub(super) fn refs_record(label: &'static str, refs: &[String]) -> IoValue {
    record(label, vec![molten_preserves_shell::refs_sequence(refs)])
}

pub(super) fn optional_ref_value(value: Option<&str>) -> IoValue {
    molten_preserves_shell::optional_ref_value(value)
}

pub(super) fn optional_string_value(value: Option<&str>) -> IoValue {
    molten_preserves_shell::optional_string_value(value)
}

pub(super) fn parse_optional_ref_value(value: &Value<IoValue>) -> Result<Option<String>> {
    molten_preserves_shell::parse_optional_ref_styled(
        value,
        "optional ref",
        molten_preserves_shell::ContentRefErrorStyle::ExpectedForField,
    )
}

pub(super) fn parse_optional_string_value(value: &Value<IoValue>) -> Result<Option<String>> {
    molten_preserves_shell::parse_optional_string_value(value, "optional string")
}

pub(super) fn record_string(value: &Value<IoValue>, label: &str) -> Result<String> {
    molten_preserves_shell::record_string_field(value, molten_preserves_shell::RecordField {
        record: label,
        field: label,
    })
}

pub(super) fn record_ref(value: &Value<IoValue>, label: &str) -> Result<String> {
    let value = value_to_iovalue(value);
    let record = simple_record(&value, label, 1)?;
    required_ref(&record[0], label)
}

pub(super) fn record_optional_ref(value: &Value<IoValue>, label: &str) -> Result<Option<String>> {
    let value = value_to_iovalue(value);
    let record = simple_record(&value, label, 1)?;
    parse_optional_ref_value(&record[0])
}

pub(super) fn record_u64(value: &Value<IoValue>, label: &str) -> Result<u64> {
    let value = value_to_iovalue(value);
    let record = simple_record(&value, label, 1)?;
    required_u64(&record[0], label)
}

pub(super) fn record_ref_sequence(value: &Value<IoValue>, label: &str) -> Result<Vec<String>> {
    let value = value_to_iovalue(value);
    let record = simple_record(&value, label, 1)?;
    let items = required_sequence(&record[0], label)?;
    let mut refs = Vec::with_capacity(items.len());
    for item in items.iter() {
        refs.push(required_ref(item, label)?);
    }
    Ok(refs)
}

pub(super) fn parse_checks(value: &Value<IoValue>) -> Result<Vec<String>> {
    molten_preserves_shell::parse_status_checks(value, &["pass", "fail"], None, "typed storage")
}

pub(super) fn require_check(
    checks: &[String],
    expected: &str,
    context: molten_preserves_shell::FieldLabel<'_>,
) -> Result<()> {
    molten_preserves_shell::require_check_name(checks, expected, context)
}

pub(super) fn require_schema(
    value: &Value<IoValue>,
    expected: &str,
    context: molten_preserves_shell::FieldLabel<'_>,
) -> Result<()> {
    molten_preserves_shell::require_schema_field(value, expected, context)
}

pub(super) fn simple_record<'a>(
    value: &'a IoValue,
    label: &str,
    arity: usize,
) -> Result<std::borrow::Cow<'a, preserves::Record<Value<IoValue>>>> {
    molten_preserves_shell::simple_record_fields(value, label, arity.to_u64("record arity")?)
}

pub(super) fn required_sequence<'a>(
    value: &'a Value<IoValue>,
    field: &str,
) -> Result<std::borrow::Cow<'a, [Value<IoValue>]>> {
    Ok(match molten_preserves_shell::required_sequence_field(value, field)? {
        std::borrow::Cow::Borrowed(items) => std::borrow::Cow::Borrowed(items.as_slice()),
        std::borrow::Cow::Owned(items) => std::borrow::Cow::Owned(items),
    })
}

pub(super) fn required_string(value: &Value<IoValue>, field: &str) -> Result<String> {
    molten_preserves_shell::required_string_field(value, field)
}

pub(super) fn required_u64(value: &Value<IoValue>, field: &str) -> Result<u64> {
    molten_preserves_shell::required_u64_field(value, field)
}

pub(super) fn validate_handler_profile(profile: &str) -> Result<()> {
    molten_preserves_shell::validate_vocabulary(
        profile,
        &[STORAGE_HANDLER_PROFILE_REDB],
        molten_preserves_shell::FieldLabel("typed storage handler profile"),
    )
}

pub(super) fn validate_schema_identity_mode(mode: &str) -> Result<()> {
    if mode == SCHEMA_IDENTITY_MODE_INFERRED_PRESERVES_CLASS {
        Ok(())
    } else {
        Err(Failure::invalid_harness(format!(
            "unsupported typed storage schema identity mode {mode}; mutable names are not storage identity"
        )))
    }
}

pub(super) fn validate_no_executable_authority(value: &IoValue, context: &str) -> Result<()> {
    let text = molten_preserves_shell::to_text(value)?;
    for marker in FORBIDDEN_EXECUTABLE_AUTHORITY_MARKERS {
        if text.contains(marker) {
            return Err(Failure::invalid_harness(format!(
                "{context} rejects serialized function, closure, mutable name, or raw decoder authority marker {marker}"
            )));
        }
    }
    Ok(())
}

pub(super) fn default_consumer_refs() -> Vec<String> {
    Vec::new()
}

pub(super) fn default_decoder_artifact_refs() -> Vec<String> {
    Vec::new()
}

pub(super) fn capability_refs(admission: &Admission) -> Vec<String> {
    vec![admission.capability_ref.clone()]
}

pub(super) fn retention_refs(slot: KeySlot<'_>) -> Vec<String> {
    let label = format!("{}:{}", slot.namespace, slot.key);
    vec![local_ref(LocalRefTag {
        kind: "storage-retention",
        label: &label,
    })]
}

pub(super) fn provenance_refs_for_put(input: &PutInput) -> Vec<String> {
    let label = format!("{}:{}", input.namespace, input.key);
    sorted_unique_strings(vec![
        input.producer_ref.clone(),
        local_ref(LocalRefTag {
            kind: "storage-provenance",
            label: &label,
        }),
    ])
}

pub(super) fn default_recipe_refs(tag: LocalRefTag<'_>) -> Vec<String> {
    vec![local_ref(tag)]
}

pub(super) fn migration_effect_manifest_ref(input: &MigrationRecipeInput) -> Result<String> {
    let operations = [MIGRATION_OPERATION.to_string()];
    let manifest = effect_manifest_value(EffectManifestInput {
        producer_ref: &input.transformer_ref,
        namespace: MIGRATION_RECIPE_NAMESPACE,
        schema_ref: &input.target_schema_ref,
        operations: &operations,
    })?;
    canonical_hash(&manifest)
}

pub(super) fn local_ref(tag: LocalRefTag<'_>) -> String {
    let value = record("typed-storage-local-ref", vec![string(tag.kind), string(tag.label)]);
    match canonical_hash(&value) {
        Ok(reference) => reference,
        Err(error) => {
            molten_preserves_shell::content_ref_from_bytes(format!("typed-storage-local-ref-error:{error}").as_bytes())
        }
    }
}
