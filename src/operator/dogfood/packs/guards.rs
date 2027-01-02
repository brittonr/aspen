use super::super::*;

pub(in super::super) fn parse_checks(value: &Value<IoValue>) -> Result<Vec<(String, String)>> {
    let pairs = crate::codec::parse_check_pairs(
        value,
        "checks",
        Some(crate::bounded::u64_from_usize(MAX_OPERATOR_REFS, "operator checks")?),
        crate::codec::FieldLabel("operator"),
    )?;
    for (name, status) in &pairs {
        if status != "pass" && status != "fail" && status != "diagnostic" {
            return Err(Failure::invalid_harness(format!("operator check {name} has status {status}")));
        }
    }
    Ok(pairs)
}

pub(in super::super) fn workflow_check_pass(checks: &[(String, String)], expected: &str) -> bool {
    checks.iter().any(|(name, status)| name == expected && status == "pass")
}

#[derive(Clone, Copy)]
pub(in super::super) struct Context<'a>(pub(in super::super) &'a str);

pub(in super::super) fn require_check(checks: &[(String, String)], expected: &str, context: Context<'_>) -> Result<()> {
    if checks.iter().any(|(name, _)| name == expected) {
        Ok(())
    } else {
        Err(Failure::invalid_harness(format!("{} missing {expected} check", context.0)))
    }
}

pub(in super::super) fn require_schema(value: &Value<IoValue>, expected: &str, context: Context<'_>) -> Result<()> {
    crate::codec::require_schema_field(value, expected, crate::codec::FieldLabel(context.0))
}

pub(in super::super) fn simple_record<'a>(
    value: &'a IoValue,
    label: &str,
    arity: usize,
) -> Result<std::borrow::Cow<'a, Record<Value<IoValue>>>> {
    crate::codec::simple_record_fields(value, label, crate::bounded::u64_from_usize(arity, "record arity")?)
}

pub(in super::super) fn required_sequence<'a>(
    value: &'a Value<IoValue>,
    field: &str,
) -> Result<std::borrow::Cow<'a, [Value<IoValue>]>> {
    match crate::codec::required_sequence_field(value, field)? {
        std::borrow::Cow::Borrowed(items) => Ok(std::borrow::Cow::Borrowed(items.as_slice())),
        std::borrow::Cow::Owned(items) => Ok(std::borrow::Cow::Owned(items)),
    }
}

pub(in super::super) fn record_string(value: &Value<IoValue>, label: &str) -> Result<String> {
    crate::codec::record_string_field(value, crate::codec::RecordField {
        record: label,
        field: label,
    })
}

pub(in super::super) fn record_bool(value: &Value<IoValue>, label: &str) -> Result<bool> {
    let value = crate::codec::value_to_iovalue(value);
    let fields = simple_record(&value, label, 1)?;
    fields[0].as_boolean().ok_or_else(|| Failure::invalid_harness(format!("expected bool for {label}")))
}

pub(in super::super) fn record_u64(value: &Value<IoValue>, label: &str) -> Result<u64> {
    let value = crate::codec::value_to_iovalue(value);
    let fields = simple_record(&value, label, 1)?;
    let number = fields[0].as_u64().ok_or_else(|| Failure::invalid_harness(format!("expected u64 for {label}")))?;
    number.map_err(|_| Failure::invalid_harness(format!("u64 out of range for {label}")))
}

pub(in super::super) fn record_ref(value: &Value<IoValue>, label: &str) -> Result<String> {
    let value = crate::codec::value_to_iovalue(value);
    let fields = simple_record(&value, label, 1)?;
    required_ref(&fields[0], label)
}

pub(in super::super) fn record_optional_ref(value: &Value<IoValue>, label: &str) -> Result<Option<String>> {
    let value = crate::codec::value_to_iovalue(value);
    let fields = simple_record(&value, label, 1)?;
    parse_optional_ref_value(&fields[0])
}

pub(in super::super) fn record_ref_sequence(value: &Value<IoValue>, label: &str) -> Result<Vec<String>> {
    record_iovalue_sequence(value, label)?
        .iter()
        .map(|item| required_ref(item.as_ref(), label))
        .collect()
}

pub(in super::super) fn record_string_sequence(value: &Value<IoValue>, label: &str) -> Result<Vec<String>> {
    record_iovalue_sequence(value, label)?
        .iter()
        .map(|item| required_string(item.as_ref(), label))
        .collect()
}

pub(in super::super) fn record_iovalue_sequence(value: &Value<IoValue>, label: &str) -> Result<Vec<IoValue>> {
    let value = crate::codec::value_to_iovalue(value);
    let fields = simple_record(&value, label, 1)?;
    let items = required_sequence(&fields[0], label)?;
    ensure_count_at_most(items.len(), CountCap(MAX_OPERATOR_REFS), label)?;
    let mut values = Vec::new();
    for item in items.iter() {
        values.push_limited_value(crate::codec::value_to_iovalue(item), MAX_OPERATOR_REFS, label)?;
    }
    Ok(values)
}

pub(in super::super) fn record_step_receipts(value: &Value<IoValue>, label: &str) -> Result<Vec<(String, String)>> {
    let items = record_iovalue_sequence(value, label)?;
    let mut receipts = Vec::new();
    for item in &items {
        let fields = simple_record(item, "step", 2)?;
        let name = required_string(&fields[0], "dogfood step receipt name")?;
        let reference = required_ref(&fields[1], "dogfood step receipt ref")?;
        receipts.push_limited_value((name, reference), MAX_OPERATOR_REFS, "dogfood step receipts")?;
    }
    Ok(receipts)
}

pub(in super::super) fn record_file_refs(value: &Value<IoValue>, label: &str) -> Result<Vec<(String, String)>> {
    let items = record_iovalue_sequence(value, label)?;
    let mut files = Vec::new();
    for item in &items {
        let fields = simple_record(item, "file", 2)?;
        let name = required_string(&fields[0], "Nix dogfood file name")?;
        let reference = required_ref(&fields[1], "Nix dogfood file ref")?;
        files.push_limited_value((name, reference), MAX_OPERATOR_REFS, "Nix dogfood file refs")?;
    }
    Ok(files)
}

pub(in super::super) fn member_ref(value: &Value<IoValue>, expected_name: &str) -> Result<String> {
    record_file_refs(value, "members")?
        .into_iter()
        .find_map(|(name, reference)| (name == expected_name).then_some(reference))
        .ok_or_else(|| Failure::invalid_harness(format!("release evidence bundle missing member {expected_name}")))
}

pub(in super::super) fn parse_optional_ref_value(value: &Value<IoValue>) -> Result<Option<String>> {
    if value.collect_simple_record("none", Some(0)).is_some() {
        return Ok(None);
    }
    if let Some(some) = value.collect_simple_record("some", Some(1)) {
        return required_ref(&some[0], "optional ref").map(Some);
    }
    required_ref(value, "optional ref").map(Some)
}

pub(in super::super) fn required_string(value: &Value<IoValue>, field: &str) -> Result<String> {
    crate::codec::required_string_field(value, field)
}

pub(in super::super) fn required_ref(value: &Value<IoValue>, field: &str) -> Result<String> {
    let value = required_string(value, field)?;
    validate_ref(&value, Context(field))?;
    Ok(value)
}

pub(in super::super) fn usize_to_u64(value: usize, field: &str) -> Result<u64> {
    u64::try_from(value).map_err(|error| Failure::invalid_harness(format!("{field} overflows u64: {error}")))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(in super::super) struct GcRun {
    pub(in super::super) object_ref: String,
    pub(in super::super) plan_ref: String,
    pub(in super::super) plan_decision: String,
    pub(in super::super) plan_diagnostics: Vec<String>,
    pub(in super::super) apply_ref: String,
    pub(in super::super) apply_decision: String,
    pub(in super::super) apply_diagnostics: Vec<String>,
    pub(in super::super) execution_ref: String,
    pub(in super::super) execution_decision: String,
    pub(in super::super) execution_diagnostics: Vec<String>,
    pub(in super::super) audit_ref: String,
    pub(in super::super) audit_decision: String,
    pub(in super::super) audit_diagnostics: Vec<String>,
    pub(in super::super) explain_ref: String,
    pub(in super::super) bundle_ref: String,
    pub(in super::super) bundle_profile_ref: String,
    pub(in super::super) bundle_verify_ref: String,
    pub(in super::super) bundle_verify_decision: String,
    pub(in super::super) bundle_diagnostics: Vec<String>,
    pub(in super::super) catalog_request_ref: String,
    pub(in super::super) catalog_receipt_ref: String,
    pub(in super::super) catalog_response_ref: String,
    pub(in super::super) catalog_decision: String,
    pub(in super::super) artifact_refs: Vec<String>,
}
