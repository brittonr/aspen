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
    record[0]
        .as_u64()
        .ok_or_else(|| MoltenError::invalid_harness(format!("expected u64 for {context}")))?
        .map_err(|error| MoltenError::invalid_harness(format!("u64 out of range for {context}: {error}")))
}

pub(in super::super) fn require_schema(value: &Value<IoValue>, expected: &str, context: &str) -> Result<()> {
    let actual = required_string(value, context)?;
    if actual == expected {
        Ok(())
    } else {
        Err(MoltenError::invalid_harness(format!("unexpected {context} schema {actual}; expected {expected}")))
    }
}

pub(in super::super) fn simple_record<'a>(
    value: &'a IoValue,
    label: &str,
    arity: usize,
) -> Result<std::borrow::Cow<'a, Record<Value<IoValue>>>> {
    value
        .collect_simple_record(label, Some(arity))
        .ok_or_else(|| MoltenError::invalid_harness(format!("expected <{label} ...> with arity {arity}")))
}

pub(in super::super) fn simple_field_record<'a>(
    value: &'a Value<IoValue>,
    label: &str,
    context: &str,
) -> Result<std::borrow::Cow<'a, Record<Value<IoValue>>>> {
    value
        .collect_simple_record(label, Some(1))
        .ok_or_else(|| MoltenError::invalid_harness(format!("expected <{label} ...> for {context}")))
}

pub(in super::super) fn required_string(value: &Value<IoValue>, context: &str) -> Result<String> {
    value
        .as_string()
        .map(|value| value.into_owned())
        .ok_or_else(|| MoltenError::invalid_harness(format!("expected string for {context}")))
}

pub(in super::super) fn validate_ref_list(label: &str, refs: &[String]) -> Result<()> {
    if refs.len() > MAX_VM_VALIDATION_ITEMS {
        return Err(MoltenError::invalid_harness(format!(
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
        return Err(MoltenError::invalid_harness(format!(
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
    if value.trim().is_empty() {
        Err(MoltenError::invalid_harness(format!("VM {label} must not be empty")))
    } else {
        Ok(())
    }
}

pub(in super::super) fn validate_decision(decision: &str) -> Result<()> {
    match decision {
        "pass" | "deny" => Ok(()),
        other => Err(MoltenError::invalid_harness(format!("unsupported VM decision {other}; expected pass or deny"))),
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
        return Err(MoltenError::invalid_harness("VM validation diagnostics exceeded bound"));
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
