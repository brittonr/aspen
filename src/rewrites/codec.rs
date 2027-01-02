use super::*;

pub(super) fn scoped_refs(root: &Path, roots: &[String], include_dependencies: bool) -> Result<OrderedSet<String>> {
    validate_refs(roots, "rewrite scope root ref")?;
    let mut scoped = OrderedSet::new();
    let mut stack = roots.to_vec();
    while let Some(current) = stack.pop() {
        if !scoped.insert(current.clone()) || !include_dependencies {
            continue;
        }
        for dependency in crate::objects::direct_dependencies(root, &current)? {
            stack.push(dependency);
        }
    }
    Ok(scoped)
}

pub(super) fn impacted_refs(root: &Path, diffs: &[RewriteDiff]) -> Result<Vec<String>> {
    let mut impacted = OrderedSet::new();
    for diff in diffs {
        for reference in crate::objects::impact_refs(root, std::slice::from_ref(&diff.artifact_ref))? {
            impacted.insert(reference);
        }
    }
    Ok(impacted.into_iter().collect())
}

pub(super) fn preview_text(value: &IoValue) -> Result<String> {
    let text = to_text(value)?;
    const LIMIT: usize = 240;
    if text.chars().count() > LIMIT {
        let mut truncated = text.chars().take(LIMIT).collect::<String>();
        truncated.push('…');
        Ok(truncated)
    } else {
        Ok(text)
    }
}

pub(super) fn record_label_name(value: &IoValue) -> String {
    value.label().as_symbol().map(|label| label.into_owned()).unwrap_or_else(|| "record".to_string())
}

pub(super) fn validate_query_input(input: &RewriteQueryInput) -> Result<()> {
    validate_refs(&input.root_refs, "rewrite query root ref")?;
    validate_refs(&input.policy_refs, "rewrite query policy ref")?;
    validate_refs(&input.capability_refs, "rewrite query capability ref")?;
    validate_refs(&input.hidden_refs, "rewrite query hidden ref")?;
    for kind in &input.artifact_kinds {
        validate_non_empty(kind, crate::codec::FieldLabel("rewrite query artifact kind"))?;
    }
    validate_pattern(&input.pattern)
}

pub(super) fn validate_plan_input(input: &RewritePlanInput) -> Result<()> {
    validate_query_input(&input.query)?;
    validate_ref(&input.planner_ref, crate::codec::FieldLabel("rewrite planner ref"))?;
    validate_refs(&input.policy_refs, "rewrite plan policy ref")?;
    validate_refs(&input.capability_refs, "rewrite plan capability ref")?;
    validate_refs(&input.transcript_refs, "rewrite plan transcript ref")?;
    validate_refs(&input.schema_migration_recipe_refs, "rewrite plan schema migration recipe ref")?;
    if input.policy_refs.is_empty() {
        return Err(Failure::invalid_harness("rewrite plan requires explicit policy refs"));
    }
    if input.capability_refs.is_empty() {
        return Err(Failure::invalid_harness("rewrite plan requires explicit capability refs"));
    }
    match &input.replacement {
        RewriteReplacement::StringValue { from, .. } => {
            validate_non_empty(from, crate::codec::FieldLabel("rewrite replacement from string"))
        }
    }
}

pub(super) fn validate_pattern(pattern: &RewritePattern) -> Result<()> {
    match pattern {
        RewritePattern::Any => Ok(()),
        RewritePattern::ArtifactKind(value)
        | RewritePattern::RecordLabel(value)
        | RewritePattern::StringEquals(value)
        | RewritePattern::StringContains(value)
        | RewritePattern::SchemaShapeKind(value) => {
            validate_non_empty(value, crate::codec::FieldLabel("rewrite pattern"))
        }
        RewritePattern::RefContains(value) => validate_ref(value, crate::codec::FieldLabel("rewrite ref pattern")),
    }
}

pub(super) fn refs_sequence(refs: &[String]) -> IoValue {
    crate::codec::refs_sequence(refs)
}

pub(super) fn checks_value(names: &[&str]) -> IoValue {
    crate::codec::passing_checks_value(names)
}

pub(super) fn checks_value_from_pairs(checks: &[(&str, &str)]) -> IoValue {
    crate::codec::checks_value(checks)
}

pub(super) fn parse_checks(value: &Value<IoValue>) -> Result<Vec<String>> {
    crate::codec::parse_status_checks(
        value,
        &["pass", "fail"],
        Some(crate::bounded::u64_from_usize(MAX_REWRITE_ITEMS, "rewrite checks")?),
        "rewrite",
    )
}

/// Requires check names only: this establishes record shape, not verification. Statuses, including
/// a constant `pass` on a denial label, are producer-described; admission uses the decision and
/// bound refs.
pub(super) fn require_check(checks: &[String], expected: &str, context: crate::codec::FieldLabel<'_>) -> Result<()> {
    crate::codec::require_check_name(checks, expected, context)
}

pub(super) fn require_schema(
    value: &Value<IoValue>,
    expected: &str,
    context: crate::codec::FieldLabel<'_>,
) -> Result<()> {
    crate::codec::require_schema_field(value, expected, context)
}

pub(super) fn simple_record<'a>(
    value: &'a IoValue,
    label: &str,
    arity: usize,
) -> Result<std::borrow::Cow<'a, Record<Value<IoValue>>>> {
    crate::codec::simple_record_fields(value, label, crate::bounded::u64_from_usize(arity, "record arity")?)
}

pub(super) fn required_sequence<'a>(
    value: &'a Value<IoValue>,
    field: &str,
) -> Result<std::borrow::Cow<'a, [Value<IoValue>]>> {
    match crate::codec::required_sequence_field(value, field)? {
        std::borrow::Cow::Borrowed(items) => Ok(std::borrow::Cow::Borrowed(items.as_slice())),
        std::borrow::Cow::Owned(items) => Ok(std::borrow::Cow::Owned(items)),
    }
}

pub(super) fn record_string(value: &Value<IoValue>, label: &str) -> Result<String> {
    crate::codec::record_string_field(value, crate::codec::RecordField {
        record: label,
        field: label,
    })
}

pub(super) fn record_ref(value: &Value<IoValue>, label: &str) -> Result<String> {
    let value = value_to_iovalue(value);
    let record = simple_record(&value, label, 1)?;
    required_ref(&record[0], label)
}

pub(super) fn record_ref_sequence(value: &Value<IoValue>, label: &str) -> Result<Vec<String>> {
    let value = value_to_iovalue(value);
    let record = simple_record(&value, label, 1)?;
    parse_ref_sequence_value(&record[0], label)
}

pub(super) fn record_string_sequence(value: &Value<IoValue>, label: &str) -> Result<Vec<String>> {
    let value = value_to_iovalue(value);
    let record = simple_record(&value, label, 1)?;
    let items = required_sequence(&record[0], label)?;
    items.iter().map(|item| required_string(item, label)).collect()
}

pub(super) fn parse_ref_sequence_value(value: &Value<IoValue>, label: &str) -> Result<Vec<String>> {
    let items = required_sequence(value, label)?;
    items.iter().map(|item| required_ref(item, label)).collect()
}

pub(super) fn required_string(value: &Value<IoValue>, field: &str) -> Result<String> {
    crate::codec::required_string_field(value, field)
}

pub(super) fn required_ref(value: &Value<IoValue>, field: &str) -> Result<String> {
    let value = required_string(value, field)?;
    validate_ref(&value, crate::codec::FieldLabel(field))?;
    Ok(value)
}

pub(super) fn local_ref(kind: &str, refs: &[String]) -> Result<String> {
    canonical_hash(&record("rewrite-derived-ref", vec![string(kind), refs_sequence(&sorted_unique_refs(refs))]))
}

pub(super) fn merge_refs(left: &[String], right: &[String]) -> Vec<String> {
    left.iter().chain(right.iter()).cloned().collect()
}

pub(super) fn sorted_unique_refs(refs: &[String]) -> Vec<String> {
    refs.iter().cloned().collect::<OrderedSet<_>>().into_iter().collect()
}

pub(super) fn sorted_unique_strings(values: &[String]) -> Vec<String> {
    values.iter().cloned().collect::<OrderedSet<_>>().into_iter().collect()
}

pub(super) fn push_bounded<T>(
    values: &mut impl crate::bounded::VecSink<T>,
    value: T,
    maximum: usize,
    label: &str,
) -> Result<()> {
    crate::bounded::push(values, value, maximum, label)
}

pub(super) fn validate_ref(value_ref: &str, field: crate::codec::FieldLabel<'_>) -> Result<()> {
    validate_non_empty(value_ref, field)?;
    validate_content_ref(value_ref).map_err(|error| {
        Failure::invalid_harness(format!("{} must be a canonical content ref, got {value_ref}: {error}", field.0))
    })
}

pub(super) fn validate_refs(refs: &[String], field: &str) -> Result<()> {
    refs.iter().try_for_each(|value_ref| validate_ref(value_ref, crate::codec::FieldLabel(field)))
}

pub(super) fn require_refs(refs: &[String], field: &str) -> Result<()> {
    if refs.is_empty() {
        return Err(Failure::invalid_harness(format!("{field} requires at least one explicit ref")));
    }
    validate_refs(refs, field)
}

pub(super) fn validate_non_empty(value: &str, field: crate::codec::FieldLabel<'_>) -> Result<()> {
    crate::codec::validate_non_empty(value, field)
}
