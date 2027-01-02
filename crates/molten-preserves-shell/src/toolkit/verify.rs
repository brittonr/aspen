use crate::*;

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
    context: FieldLabel<'_>,
) -> Result<Vec<(String, String)>> {
    let context_name = context.as_str();
    let value = value_to_iovalue(value);
    let checks = simple_record_fields(&value, label, 1)?;
    let items = required_sequence_field(&checks[0], &format!("{context_name} checks"))?;
    if let Some(maximum) = maximum {
        let max_items = crate::bounded::usize_from_u64(maximum, &format!("{context_name} checks"))?;
        crate::bounded::ensure_count_at_most(
            crate::bounded::CountLimit {
                count: items.len(),
                maximum: max_items,
            },
            &format!("{context_name} checks"),
        )?;
    }
    let mut parsed = Vec::with_capacity(items.len());
    for item in items.iter() {
        let item = value_to_iovalue(item);
        let check = simple_record_fields(&item, molten_preserves_core::build::CHECK_LABEL, 2)?;
        let name = required_string_field(&check[0], &format!("{context_name} check name"))?;
        let status = required_string_field(&check[1], &format!("{context_name} check status"))?;
        parsed.push((name, status));
    }
    debug_assert_eq!(parsed.len(), items.len());
    debug_assert!(maximum.is_none_or(|max_items| u64::try_from(parsed.len()).is_ok_and(|len| len <= max_items)));
    Ok(parsed)
}

pub fn parse_pass_checks(value: &Value<IoValue>, label: &str, context: FieldLabel<'_>) -> Result<Vec<String>> {
    let pairs = parse_check_pairs(value, label, None, context)?;
    let mut names = Vec::with_capacity(pairs.len());
    for (name, status) in pairs {
        if status != "pass" {
            return Err(Failure::invalid_harness(format!("{} check {name} status is {status}", context.as_str())));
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
    let pairs = parse_check_pairs(value, molten_preserves_core::build::CHECKS_LABEL, maximum, FieldLabel(context))?;
    let mut names = Vec::with_capacity(pairs.len());
    for (name, status) in pairs {
        if !allowed_statuses.contains(&status.as_str()) {
            return Err(Failure::invalid_harness(format!("{context} check {name} has status {status}")));
        }
        names.push(name);
    }
    Ok(names)
}

pub fn require_check_name(checks: &[String], expected: &str, context: FieldLabel<'_>) -> Result<()> {
    if checks.iter().any(|check| check == expected) {
        Ok(())
    } else {
        Err(Failure::invalid_harness(format!("{} missing {expected} check", context.as_str())))
    }
}

pub fn require_passing_check(checks: &[(String, String)], expected: &str, context: FieldLabel<'_>) -> Result<()> {
    if checks.iter().any(|(name, status)| name == expected && status == "pass") {
        Ok(())
    } else {
        Err(Failure::invalid_harness(format!("{} missing passing {expected} check", context.as_str())))
    }
}

pub fn require_content_ref_field(reference: &str, field: FieldLabel<'_>) -> Result<()> {
    validate_content_ref_styled(reference, field, ContentRefErrorStyle::ExpectedForField)
}

pub fn validate_content_ref_fields(refs: &[String], field: &str) -> Result<()> {
    let label = FieldLabel(field);
    refs.iter().try_for_each(|reference| require_content_ref_field(reference, label))
}

pub fn parse_checks_record(value: &Value<IoValue>, maximum: u64, context: &str) -> Result<Vec<ParsedCheck>> {
    let maximum = crate::bounded::usize_from_u64(maximum, "checks")?;
    let value = value_to_iovalue(value);
    let record = simple_record_fields(&value, molten_preserves_core::build::CHECKS_LABEL, 1)?;
    let values = required_sequence_field(&record[0], "checks")?;
    crate::bounded::ensure_count_at_most(
        crate::bounded::CountLimit {
            count: values.len(),
            maximum,
        },
        "checks",
    )?;
    let mut checks = Vec::with_capacity(values.len());
    let mut seen = std::collections::BTreeSet::new();
    for item in values.iter() {
        let check = parse_check(item, context)?;
        if !seen.insert(check.name.clone()) {
            return Err(Failure::from(ViewError::DuplicateCheck {
                context: context.to_owned(),
                name: check.name,
            }));
        }
        checks.push(check);
    }
    debug_assert_eq!(checks.len(), values.len());
    debug_assert_eq!(seen.len(), checks.len());
    Ok(checks)
}

fn parse_check(item: &Value<IoValue>, context: &str) -> Result<ParsedCheck> {
    let item = value_to_iovalue(item);
    let check = simple_record_fields(&item, molten_preserves_core::build::CHECK_LABEL, 2)?;
    let name = required_string_field(&check[0], "check name")?;
    let status = required_string_field(&check[1], "check status")?;
    if !molten_preserves_core::view::ADMITTED_CHECK_STATUSES.contains(&status.as_str()) {
        return Err(Failure::from(ViewError::UnsupportedContextCheckStatus {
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
