use crate::*;

// r[impl molten.runtime_spine.canonical_preserves_identity_and_embedded_scan]
pub(crate) fn validate_optional_ref_boundary_record(
    value: &Value<IoValue>,
    field_spec: &BoundaryFieldSpec,
    spec: &BoundarySchemaSpec,
    schema_ref: &ContentRef,
) -> Result<()> {
    let record = boundary_record(value, field_spec.label, FIELD_ARITY_ONE, spec, schema_ref)?;
    let label = field_spec.label;
    debug_assert_eq!(record.fields_iter().count(), FIELD_ARITY_ONE);
    debug_assert!(!label.is_empty());
    match crate::bridge::refs::decode_optional_ref(&value_to_iovalue(&record[0])) {
        Ok(_) => Ok(()),
        Err(crate::bridge::refs::OptionalRefIssue::Shape) => {
            Err(boundary_field_error(spec, FieldLabel(label), "<none> or <some content-ref>", schema_ref))
        }
        Err(crate::bridge::refs::OptionalRefIssue::NotString) => {
            Err(boundary_field_error(spec, FieldLabel(label), "canonical content ref string", schema_ref))
        }
        Err(crate::bridge::refs::OptionalRefIssue::InvalidRef { value, error }) => {
            let error = crate::bridge::refs::ref_failure(&value, error);
            Err(Failure::invalid_harness(format!(
                "{} schema validation deny: field {label} expected canonical content ref string using schema {}: {error}",
                spec.family, schema_ref
            )))
        }
        Err(crate::bridge::refs::OptionalRefIssue::Conversion(error)) => Err(error),
    }
}

pub(crate) fn validate_checks_boundary_record(
    value: &Value<IoValue>,
    field_spec: &BoundaryFieldSpec,
    spec: &BoundarySchemaSpec,
    schema_ref: &ContentRef,
) -> Result<()> {
    let record = boundary_record(value, field_spec.label, FIELD_ARITY_ONE, spec, schema_ref)?;
    let checks = ensure_sequence(&record[0], field_spec.label, spec, schema_ref)?;
    let mut seen = std::collections::BTreeSet::new();
    for item in checks.iter() {
        let item = value_to_iovalue(item);
        let check = item.collect_simple_record("check", Some(FIELD_ARITY_TWO)).ok_or_else(|| {
            boundary_field_error(spec, FieldLabel(field_spec.label), "<check string string>", schema_ref)
        })?;
        let name = ensure_string(&check[0], "check name", spec, schema_ref)?;
        let status = ensure_string(&check[1], "check status", spec, schema_ref)?;
        if !insert_unique_name(&mut seen, name.as_ref()) {
            return Err(Failure::invalid_harness(format!(
                "{} schema validation deny: duplicate check {name} using schema {}",
                spec.family, schema_ref
            )));
        }
        CheckStatus::parse(status.as_ref()).map_err(Failure::from).map_err(|error| {
            Failure::invalid_harness(format!(
                "{} schema validation deny: unsupported check status using schema {}: {error}",
                spec.family, schema_ref
            ))
        })?;
    }
    debug_assert_eq!(seen.len(), checks.len());
    debug_assert_eq!(record.fields_iter().count(), FIELD_ARITY_ONE);
    Ok(())
}

fn insert_unique_name(seen: &mut std::collections::BTreeSet<String>, name: &str) -> bool {
    seen.insert(name.to_string())
}

pub(crate) fn validate_chain_boundary_record(
    value: &Value<IoValue>,
    field_spec: &BoundaryFieldSpec,
    spec: &BoundarySchemaSpec,
    schema_ref: &ContentRef,
) -> Result<()> {
    let value = value_to_iovalue(value);
    let chain = value
        .collect_simple_record(field_spec.label, Some(FIELD_ARITY_THREE))
        .ok_or_else(|| boundary_field_error(spec, FieldLabel(field_spec.label), "chain record", schema_ref))?;
    validate_string_record(&chain[0], "scope", spec, schema_ref)?;
    validate_string_record(&chain[1], "id", spec, schema_ref)?;
    validate_string_record(&chain[2], "epoch", spec, schema_ref)
}

pub(crate) fn validate_object_boundary_record(
    value: &Value<IoValue>,
    field_spec: &BoundaryFieldSpec,
    spec: &BoundarySchemaSpec,
    schema_ref: &ContentRef,
) -> Result<()> {
    let record = boundary_record(value, field_spec.label, FIELD_ARITY_TWO, spec, schema_ref)?;
    ensure_content_ref(&record[0], field_spec.label, spec, schema_ref)?;
    ensure_string(&record[1], field_spec.label, spec, schema_ref).map(|_| ())
}
