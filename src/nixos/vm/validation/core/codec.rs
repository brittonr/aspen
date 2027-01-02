use super::super::*;

pub(in super::super) fn required_record_ref(value: &Value<IoValue>, label: &str, context: &str) -> Result<String> {
    let reference = required_record_string(value, label, context)?;
    crate::codec::validate_content_ref(&reference)?;
    Ok(reference)
}

pub(in super::super) fn required_record_string(value: &Value<IoValue>, label: &str, context: &str) -> Result<String> {
    let record = simple_field_record(value, label, context)?;
    required_string(&record[0], context)
}

pub(in super::super) fn required_record_u64(value: &Value<IoValue>, label: &str, context: &str) -> Result<u64> {
    let record = simple_field_record(value, label, context)?;
    crate::codec::required_u64_field(&record[0], context)
}

pub(in super::super) fn require_schema(value: &Value<IoValue>, expected: &str, context: &str) -> Result<()> {
    let actual = required_string(value, context)?;
    if actual == expected {
        Ok(())
    } else {
        Err(Failure::invalid_harness(format!("unexpected {context} schema {actual}; expected {expected}")))
    }
}

pub(in super::super) fn simple_record<'a>(
    value: &'a IoValue,
    label: &str,
    arity: usize,
) -> Result<std::borrow::Cow<'a, Record<Value<IoValue>>>> {
    crate::codec::simple_record_fields(value, label, crate::bounded::u64_from_usize(arity, "record arity")?)
}

pub(in super::super) fn simple_field_record<'a>(
    value: &'a Value<IoValue>,
    label: &str,
    context: &str,
) -> Result<std::borrow::Cow<'a, Record<Value<IoValue>>>> {
    value
        .collect_simple_record(label, Some(1))
        .ok_or_else(|| Failure::invalid_harness(format!("expected <{label} ...> for {context}")))
}

pub(in super::super) fn required_string(value: &Value<IoValue>, context: &str) -> Result<String> {
    crate::codec::required_string_field(value, context)
}

pub(in super::super) fn validate_ref_list(label: &str, refs: &[String]) -> Result<()> {
    if refs.len() > MAX_VM_VALIDATION_ITEMS {
        return Err(Failure::invalid_harness(format!(
            "VM {label} ref count {} exceeds bound {MAX_VM_VALIDATION_ITEMS}",
            refs.len()
        )));
    }
    for reference in refs {
        crate::codec::validate_content_ref(reference)?;
    }
    Ok(())
}

pub(in super::super) fn validate_strings(label: &str, values: &[String]) -> Result<()> {
    if values.len() > MAX_VM_VALIDATION_ITEMS {
        return Err(Failure::invalid_harness(format!(
            "VM {label} count {} exceeds bound {MAX_VM_VALIDATION_ITEMS}",
            values.len()
        )));
    }
    for value in values {
        validate_text(label, value)?;
    }
    Ok(())
}

pub(in super::super) fn validate_text(label: &str, value: &str) -> Result<()> {
    let field = format!("VM {label}");
    crate::codec::validate_non_blank(value, crate::codec::FieldLabel(&field))
}

pub(in super::super) fn validate_decision(decision: &str) -> Result<()> {
    match decision {
        "pass" | "deny" => Ok(()),
        other => Err(Failure::invalid_harness(format!("unsupported VM decision {other}; expected pass or deny"))),
    }
}

pub(in super::super) fn push_if(
    diagnostics: &mut impl crate::bounded::VecSink<String>,
    condition: bool,
    diagnostic: &'static str,
) -> Result<()> {
    if condition {
        push_diagnostic(diagnostics, diagnostic.to_string())?;
    }
    Ok(())
}

pub(in super::super) fn push_diagnostic(
    diagnostics: &mut impl crate::bounded::VecSink<String>,
    diagnostic: String,
) -> Result<()> {
    validate_text("diagnostic", &diagnostic)?;
    if diagnostics.item_count() >= MAX_VM_VALIDATION_ITEMS {
        return Err(Failure::invalid_harness("VM validation diagnostics exceeded bound"));
    }
    diagnostics.push_item(diagnostic);
    Ok(())
}

pub(in super::super) fn value_to_iovalue(value: &Value<IoValue>) -> IoValue {
    crate::codec::value_to_iovalue(value)
}

pub(in super::super) fn record(label: &'static str, fields: Vec<IoValue>) -> IoValue {
    crate::codec::record(label, fields)
}

pub(in super::super) fn sequence(values: Vec<IoValue>) -> IoValue {
    crate::codec::sequence(values)
}

pub(in super::super) fn string(value: impl AsRef<str>) -> IoValue {
    crate::codec::string(value)
}

pub(in super::super) fn check_value(name: &'static str, state: &'static str) -> IoValue {
    record("check", vec![string(name), string(state)])
}

pub(in super::super) fn status(is_passing: bool) -> &'static str {
    if is_passing { "pass" } else { "deny" }
}

pub(in super::super) fn node_names(value: &Value<IoValue>) -> Result<Vec<String>> {
    let sequence = required_sequence_record(value, "nodes", "topology nodes")?;
    let mut nodes = Vec::with_capacity(sequence.len());
    for item in sequence.iter() {
        let node = item
            .collect_simple_record("node", Some(1))
            .ok_or_else(|| Failure::invalid_harness("topology node must be <node string>"))?;
        nodes.push(required_string(&node[0], "topology node")?);
    }
    Ok(nodes)
}

pub(in super::super) fn required_ref_sequence_record(
    value: &Value<IoValue>,
    label: &str,
    context: &str,
) -> Result<Vec<String>> {
    let refs = required_string_sequence_record(value, label, context)?;
    validate_ref_list(context, &refs)?;
    Ok(refs)
}

pub(in super::super) fn required_string_sequence_record(
    value: &Value<IoValue>,
    label: &str,
    context: &str,
) -> Result<Vec<String>> {
    let sequence = required_sequence_record(value, label, context)?;
    let mut output = Vec::with_capacity(sequence.len());
    for item in sequence.iter() {
        output.push(required_string(item, context)?);
    }
    Ok(output)
}

pub(in super::super) fn required_sequence_record(
    value: &Value<IoValue>,
    label: &str,
    context: &str,
) -> Result<Vec<Value<IoValue>>> {
    let record = simple_field_record(value, label, context)?;
    let sequence = record[0]
        .collect_sequence()
        .ok_or_else(|| Failure::invalid_harness(format!("expected sequence for {context}")))?;
    Ok(sequence.into_owned())
}
