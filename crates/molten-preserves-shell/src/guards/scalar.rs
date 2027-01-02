use crate::*;

pub(crate) fn boundary_record<'a>(
    value: &'a Value<IoValue>,
    label: &str,
    arity: usize,
    spec: &BoundarySchemaSpec,
    schema_ref: &ContentRef,
) -> Result<std::borrow::Cow<'a, preserves::Record<Value<IoValue>>>> {
    value.collect_simple_record(label, Some(arity)).ok_or_else(|| {
        Failure::invalid_harness(format!(
            "{} schema validation deny: field {label} must be <{label} ...> with arity {arity} using schema {}",
            spec.family, schema_ref
        ))
    })
}

pub(crate) fn validate_boundary_schema_id(
    value: &Value<IoValue>,
    spec: &BoundarySchemaSpec,
    schema_ref: &ContentRef,
) -> Result<()> {
    let actual_schema = value.as_string().ok_or_else(|| {
        Failure::invalid_harness(format!(
            "{} schema validation deny: schema field must be a string for schema {}",
            spec.family, schema_ref
        ))
    })?;
    if actual_schema.as_ref() == spec.schema_id {
        Ok(())
    } else {
        Err(Failure::invalid_harness(format!(
            "{} schema validation deny: unsupported schema {} expected {} using schema {}",
            spec.family,
            actual_schema.as_ref(),
            spec.schema_id,
            schema_ref
        )))
    }
}

pub(crate) fn validate_string_record(
    value: &Value<IoValue>,
    label: &str,
    spec: &BoundarySchemaSpec,
    schema_ref: &ContentRef,
) -> Result<()> {
    let record = boundary_record(value, label, FIELD_ARITY_ONE, spec, schema_ref)?;
    ensure_string(&record[0], label, spec, schema_ref).map(|_| ())
}

pub(crate) fn validate_non_empty_string_record(
    value: &Value<IoValue>,
    label: &str,
    spec: &BoundarySchemaSpec,
    schema_ref: &ContentRef,
) -> Result<()> {
    let record = boundary_record(value, label, FIELD_ARITY_ONE, spec, schema_ref)?;
    let text = ensure_string(&record[0], label, spec, schema_ref)?;
    if text.is_empty() {
        return Err(Failure::invalid_harness(format!(
            "{} schema validation deny: field {label} requires a non-empty string using schema {}",
            spec.family, schema_ref
        )));
    }
    Ok(())
}

pub(crate) fn validate_stable_id_record(
    value: &Value<IoValue>,
    label: &str,
    spec: &BoundarySchemaSpec,
    schema_ref: &ContentRef,
) -> Result<()> {
    let record = boundary_record(value, label, FIELD_ARITY_ONE, spec, schema_ref)?;
    let text = ensure_string(&record[0], label, spec, schema_ref)?;
    validate_stable_id(text.as_ref(), FieldLabel(label)).map_err(|error| {
        Failure::invalid_harness(format!(
            "{} schema validation deny: field {label} expected stable id using schema {}: {error}",
            spec.family, schema_ref
        ))
    })
}

pub(crate) fn validate_decision_record(
    value: &Value<IoValue>,
    label: &str,
    spec: &BoundarySchemaSpec,
    schema_ref: &ContentRef,
) -> Result<()> {
    let record = boundary_record(value, label, FIELD_ARITY_ONE, spec, schema_ref)?;
    let text = ensure_string(&record[0], label, spec, schema_ref)?;
    Decision::parse(text.as_ref()).map(|_| ()).map_err(Failure::from).map_err(|error| {
        Failure::invalid_harness(format!(
            "{} schema validation deny: field {label} expected decision using schema {}: {error}",
            spec.family, schema_ref
        ))
    })
}

pub(crate) fn validate_u64_record(
    value: &Value<IoValue>,
    label: &str,
    spec: &BoundarySchemaSpec,
    schema_ref: &ContentRef,
) -> Result<()> {
    let record = boundary_record(value, label, FIELD_ARITY_ONE, spec, schema_ref)?;
    record[0]
        .as_u64()
        .ok_or_else(|| boundary_field_error(spec, FieldLabel(label), "u64", schema_ref))?
        .map(|_| ())
        .map_err(|error| {
            Failure::invalid_harness(format!(
                "{} schema validation deny: field {label} u64 out of range using schema {}: {error}",
                spec.family, schema_ref
            ))
        })
}

pub(crate) fn validate_ref_record(
    value: &Value<IoValue>,
    label: &str,
    spec: &BoundarySchemaSpec,
    schema_ref: &ContentRef,
) -> Result<()> {
    let record = boundary_record(value, label, FIELD_ARITY_ONE, spec, schema_ref)?;
    ensure_content_ref(&record[0], label, spec, schema_ref)
}

pub(crate) fn validate_ref_sequence_record(
    value: &Value<IoValue>,
    label: &str,
    spec: &BoundarySchemaSpec,
    schema_ref: &ContentRef,
) -> Result<()> {
    validate_ref_sequence_record_with_contract(RefSequenceContractInput {
        value,
        label,
        spec,
        schema_ref,
        require_non_empty: false,
        require_unique: false,
    })
}

pub(crate) struct RefSequenceContractInput<'a> {
    pub(crate) value: &'a Value<IoValue>,
    pub(crate) label: &'a str,
    pub(crate) spec: &'a BoundarySchemaSpec,
    pub(crate) schema_ref: &'a ContentRef,
    pub(crate) require_non_empty: bool,
    pub(crate) require_unique: bool,
}

pub(crate) fn validate_ref_sequence_record_with_contract(input: RefSequenceContractInput<'_>) -> Result<()> {
    let RefSequenceContractInput {
        value,
        label,
        spec,
        schema_ref,
        require_non_empty,
        require_unique,
    } = input;
    let record = boundary_record(value, label, FIELD_ARITY_ONE, spec, schema_ref)?;
    let sequence = ensure_sequence(&record[0], label, spec, schema_ref)?;
    if require_non_empty && sequence.is_empty() {
        return Err(Failure::invalid_harness(format!(
            "{} schema validation deny: field {label} requires a non-empty ref sequence using schema {}",
            spec.family, schema_ref
        )));
    }
    let mut seen = std::collections::BTreeSet::new();
    for item in sequence.iter() {
        let reference = ensure_content_ref_string(item, label, spec, schema_ref)?;
        if require_unique && !seen.insert(reference.clone()) {
            return Err(Failure::invalid_harness(format!(
                "{} schema validation deny: field {label} duplicate ref {reference} using schema {}",
                spec.family, schema_ref
            )));
        }
    }
    debug_assert!(!require_non_empty || !sequence.is_empty());
    debug_assert!(!require_unique || seen.len() == sequence.len());
    Ok(())
}

pub(crate) fn validate_string_sequence_record(
    value: &Value<IoValue>,
    label: &str,
    spec: &BoundarySchemaSpec,
    schema_ref: &ContentRef,
) -> Result<()> {
    let record = boundary_record(value, label, FIELD_ARITY_ONE, spec, schema_ref)?;
    let sequence = ensure_sequence(&record[0], label, spec, schema_ref)?;
    for item in sequence.iter() {
        ensure_string(item, label, spec, schema_ref)?;
    }
    Ok(())
}

pub(crate) fn validate_unique_string_sequence_record(
    value: &Value<IoValue>,
    label: &str,
    spec: &BoundarySchemaSpec,
    schema_ref: &ContentRef,
) -> Result<()> {
    let record = boundary_record(value, label, FIELD_ARITY_ONE, spec, schema_ref)?;
    let sequence = ensure_sequence(&record[0], label, spec, schema_ref)?;
    let mut seen = std::collections::BTreeSet::new();
    for item in sequence.iter() {
        let text = ensure_string(item, label, spec, schema_ref)?;
        if !insert_unique_text(&mut seen, text.as_ref()) {
            return Err(Failure::invalid_harness(format!(
                "{} schema validation deny: field {label} duplicate string {text} using schema {}",
                spec.family, schema_ref
            )));
        }
    }
    Ok(())
}

fn insert_unique_text(seen: &mut std::collections::BTreeSet<String>, text: &str) -> bool {
    seen.insert(text.to_string())
}

pub(crate) fn validate_any_sequence_record(
    value: &Value<IoValue>,
    label: &str,
    spec: &BoundarySchemaSpec,
    schema_ref: &ContentRef,
) -> Result<()> {
    let record = boundary_record(value, label, FIELD_ARITY_ONE, spec, schema_ref)?;
    ensure_sequence(&record[0], label, spec, schema_ref).map(|_| ())
}
