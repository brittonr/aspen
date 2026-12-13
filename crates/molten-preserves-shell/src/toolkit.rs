use super::*;

pub fn optional_content_ref_string(value: &Value<IoValue>, field: &str) -> Result<Option<String>> {
    Ok(optional_content_ref(value, field)?.map(ContentRef::into_string))
}

pub fn required_sequence_field<'a>(
    value: &'a Value<IoValue>,
    field: &str,
) -> Result<std::borrow::Cow<'a, Vec<Value<IoValue>>>> {
    value.collect_sequence().ok_or_else(|| {
        MoltenError::from(ViewError::ExpectedSequence {
            field: field.to_owned(),
        })
    })
}

pub fn record_string_field(value: &Value<IoValue>, record_name: &str, field: &str) -> Result<String> {
    let value = value_to_iovalue(value);
    let record = simple_record_fields(&value, record_name, 1)?;
    required_string_field(&record[0], field)
}

pub fn record_content_ref(value: &Value<IoValue>, record_name: &str, field: &str) -> Result<ContentRef> {
    let value = value_to_iovalue(value);
    let record = simple_record_fields(&value, record_name, 1)?;
    required_content_ref(&record[0], field)
}

pub fn record_content_ref_string(value: &Value<IoValue>, record_name: &str, field: &str) -> Result<String> {
    Ok(record_content_ref(value, record_name, field)?.into_string())
}

pub fn record_content_ref_sequence(
    value: &Value<IoValue>,
    record_name: &str,
    field: &str,
    maximum: u64,
) -> Result<Vec<ContentRef>> {
    let maximum = crate::bounded::usize_from_u64(maximum, field)?;
    let value = value_to_iovalue(value);
    let record = simple_record_fields(&value, record_name, 1)?;
    let values = required_sequence_field(&record[0], field)?;
    crate::bounded::ensure_count_at_most(values.len(), maximum, field)?;
    let mut refs = Vec::with_capacity(values.len());
    for item in values.iter() {
        refs.push(required_content_ref(item, field)?);
    }
    Ok(refs)
}

pub fn record_content_ref_strings(
    value: &Value<IoValue>,
    record_name: &str,
    field: &str,
    maximum: u64,
) -> Result<Vec<String>> {
    Ok(record_content_ref_sequence(value, record_name, field, maximum)?
        .into_iter()
        .map(ContentRef::into_string)
        .collect())
}

pub fn optional_value(value: Option<IoValue>) -> IoValue {
    let none = molten_preserves_core::identity::NONE_LABEL;
    let some = molten_preserves_core::identity::SOME_LABEL;
    value.map_or_else(|| record(none, Vec::new()), |value| record(some, vec![value]))
}

pub fn optional_string_value(value: Option<&str>) -> IoValue {
    optional_value(value.map(string))
}

pub fn optional_u64_value(value: Option<u64>) -> IoValue {
    optional_value(value.map(u64_value))
}

pub fn optional_ref_value(value: Option<&str>) -> IoValue {
    optional_string_value(value)
}

pub fn refs_sequence(refs: &[String]) -> IoValue {
    sequence(refs.iter().map(string).collect())
}

// r[impl molten.preserves_rail_toolkit.check_sets]
pub fn checks_value(checks: &[(&str, &str)]) -> IoValue {
    let check = molten_preserves_core::build::CHECK_LABEL;
    record(molten_preserves_core::build::CHECKS_LABEL, vec![sequence(
        checks.iter().map(|(name, status)| record(check, vec![string(name), string(status)])).collect(),
    )])
}

pub fn checks_value_with_label(label: &'static str, names: &[&str]) -> IoValue {
    let check = molten_preserves_core::build::CHECK_LABEL;
    record(label, vec![sequence(
        names.iter().map(|name| record(check, vec![string(name), string("pass")])).collect(),
    )])
}

pub fn passing_checks_value(names: &[&str]) -> IoValue {
    checks_value_with_label(molten_preserves_core::build::CHECKS_LABEL, names)
}

pub fn parse_check_pairs(
    value: &Value<IoValue>,
    label: &str,
    maximum: Option<u64>,
    context: &str,
) -> Result<Vec<(String, String)>> {
    let value = value_to_iovalue(value);
    let checks = simple_record_fields(&value, label, 1)?;
    let items = required_sequence_field(&checks[0], &format!("{context} checks"))?;
    if let Some(maximum) = maximum {
        let limit = crate::bounded::usize_from_u64(maximum, &format!("{context} checks"))?;
        crate::bounded::ensure_count_at_most(items.len(), limit, &format!("{context} checks"))?;
    }
    let mut parsed = Vec::with_capacity(items.len());
    for item in items.iter() {
        let item = value_to_iovalue(item);
        let check = simple_record_fields(&item, molten_preserves_core::build::CHECK_LABEL, 2)?;
        let name = required_string_field(&check[0], &format!("{context} check name"))?;
        let status = required_string_field(&check[1], &format!("{context} check status"))?;
        parsed.push((name, status));
    }
    Ok(parsed)
}

pub fn parse_pass_checks(value: &Value<IoValue>, label: &str, context: &str) -> Result<Vec<String>> {
    let pairs = parse_check_pairs(value, label, None, context)?;
    let mut names = Vec::with_capacity(pairs.len());
    for (name, status) in pairs {
        if status != "pass" {
            return Err(MoltenError::invalid_harness(format!("{context} check {name} status is {status}")));
        }
        names.push(name);
    }
    Ok(names)
}

pub fn parse_status_checks(
    value: &Value<IoValue>,
    allowed_statuses: &[&str],
    maximum: Option<u64>,
    context: &str,
) -> Result<Vec<String>> {
    let pairs = parse_check_pairs(value, molten_preserves_core::build::CHECKS_LABEL, maximum, context)?;
    let mut names = Vec::with_capacity(pairs.len());
    for (name, status) in pairs {
        if !allowed_statuses.contains(&status.as_str()) {
            return Err(MoltenError::invalid_harness(format!("{context} check {name} has status {status}")));
        }
        names.push(name);
    }
    Ok(names)
}

pub fn require_check_name(checks: &[String], expected: &str, context: &str) -> Result<()> {
    if checks.iter().any(|check| check == expected) {
        Ok(())
    } else {
        Err(MoltenError::invalid_harness(format!("{context} missing {expected} check")))
    }
}

pub fn require_passing_check(checks: &[(String, String)], expected: &str, context: &str) -> Result<()> {
    if checks.iter().any(|(name, status)| name == expected && status == "pass") {
        Ok(())
    } else {
        Err(MoltenError::invalid_harness(format!("{context} missing passing {expected} check")))
    }
}

pub fn require_content_ref_field(reference: &str, field: &str) -> Result<()> {
    validate_content_ref(reference).map_err(|error| {
        MoltenError::invalid_harness(format!("expected canonical content ref for {field}, got {reference}: {error}"))
    })
}

pub fn validate_content_ref_fields(refs: &[String], field: &str) -> Result<()> {
    refs.iter().try_for_each(|reference| require_content_ref_field(reference, field))
}

pub fn parse_checks_record(value: &Value<IoValue>, maximum: u64, context: &str) -> Result<Vec<ParsedCheck>> {
    let maximum = crate::bounded::usize_from_u64(maximum, "checks")?;
    let value = value_to_iovalue(value);
    let record = simple_record_fields(&value, molten_preserves_core::build::CHECKS_LABEL, 1)?;
    let values = required_sequence_field(&record[0], "checks")?;
    crate::bounded::ensure_count_at_most(values.len(), maximum, "checks")?;
    let mut checks = Vec::with_capacity(values.len());
    let mut seen = std::collections::BTreeSet::new();
    for item in values.iter() {
        let check = parse_check(item, context)?;
        if !seen.insert(check.name.clone()) {
            return Err(MoltenError::from(ViewError::DuplicateCheck {
                context: context.to_owned(),
                name: check.name,
            }));
        }
        checks.push(check);
    }
    Ok(checks)
}

pub(super) fn parse_check(item: &Value<IoValue>, context: &str) -> Result<ParsedCheck> {
    let item = value_to_iovalue(item);
    let check = simple_record_fields(&item, molten_preserves_core::build::CHECK_LABEL, 2)?;
    let name = required_string_field(&check[0], "check name")?;
    let status = required_string_field(&check[1], "check status")?;
    if !molten_preserves_core::view::ADMITTED_CHECK_STATUSES.contains(&status.as_str()) {
        return Err(MoltenError::from(ViewError::UnsupportedContextCheckStatus {
            context: context.to_owned(),
            status,
        }));
    }
    Ok(ParsedCheck { name, status })
}

/// Requires check names only: this establishes record shape, not verification. Statuses, including
/// a constant `pass` on a denial label, are producer-described; admission uses the decision and
/// bound refs.
// r[impl molten.preserves_rail_toolkit.check_sets]
pub fn require_checks_present(checks: &[ParsedCheck], expected: &[&str], context: &str) -> Result<()> {
    Ok(molten_preserves_core::view::require_checks_present(checks, expected, context)?)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BoundaryFieldKind {
    SchemaId,
    AnyRecord,
    AnySequenceRecord,
    ChainRecord,
    ChecksRecord,
    ConformanceRecord,
    DecisionRecord,
    FileRefsRecord,
    HostcallDescriptorsRecord,
    NonEmptyRefSequenceRecord,
    NonEmptyStringRecord,
    ObjectRecord,
    OptionalRefRecord,
    RefAndStringRecord,
    RefRecord,
    RefSequenceRecord,
    StableIdRecord,
    StringAndRefRecord,
    StringRecord,
    StringSequenceRecord,
    UniqueRefSequenceRecord,
    UniqueStringSequenceRecord,
    TwoRefsRecord,
    U64Record,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BoundaryFieldSpec {
    pub label: &'static str,
    pub kind: BoundaryFieldKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BoundarySchemaSpec {
    pub family: &'static str,
    pub version: &'static str,
    pub record_label: &'static str,
    pub schema_id: &'static str,
    pub fields: &'static [BoundaryFieldSpec],
}

impl BoundarySchemaSpec {
    pub fn arity(&self) -> Result<u64> {
        crate::bounded::u64_from_usize(self.fields.len(), "boundary schema arity")
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoundarySchemaValidation {
    pub family: String,
    pub schema_ref: ContentRef,
    pub value_ref: ContentRef,
    pub decision: String,
    pub diagnostics: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoundaryReport {
    pub family: String,
    pub schema_ref: ContentRef,
    pub input_bytes_ref: ContentRef,
    pub decoded_value_ref: ContentRef,
    pub typed_value_ref: ContentRef,
    pub decision: String,
    pub diagnostics: Vec<String>,
}
