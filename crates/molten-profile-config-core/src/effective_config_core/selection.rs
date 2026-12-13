use super::*;

pub(super) fn select_source<'a>(
    field: &str,
    sources: &'a [SourceInput],
    diagnostics: &mut impl crate::bounded::VecSink<String>,
) -> Result<&'a SourceInput> {
    let mut selected = sources
        .first()
        .ok_or_else(|| MoltenError::invalid_harness(format!("field {field} has no sources")))?;
    for source in sources.iter().skip(1) {
        let selected_precedence = source_precedence(&selected.source_class);
        let source_precedence = source_precedence(&source.source_class);
        if source_precedence > selected_precedence {
            selected = source;
            continue;
        }
        if source_precedence == selected_precedence && source.value != selected.value {
            diagnostics
                .push_item(format!("conflicting-sources:{field}:{}:{}", selected.source_class, source.source_class));
        }
    }
    if selected.source_class == "cli-override" && !selected.admitted_override {
        diagnostics.push_item(format!("unadmitted-cli-override:{field}"));
    }
    Ok(selected)
}

pub(super) fn merged_caveats(sources: &[SourceInput]) -> Result<Vec<String>> {
    let mut caveats = OrderedSet::new();
    for source in sources {
        for caveat in &source.caveats {
            caveats.insert(caveat.clone());
        }
    }
    ensure_caveat_bound(caveats.len(), "effective config merged caveats")?;
    Ok(caveats.into_iter().collect())
}

fn source_precedence(source_class: &str) -> u8 {
    match source_class {
        "cli-override" => SOURCE_PRECEDENCE_CLI,
        "profile" => SOURCE_PRECEDENCE_PROFILE,
        "environment" => SOURCE_PRECEDENCE_ENV,
        "ledger" => SOURCE_PRECEDENCE_LEDGER,
        "default" => SOURCE_PRECEDENCE_DEFAULT,
        _ => SOURCE_PRECEDENCE_DEFAULT,
    }
}

pub(super) fn validate_source_class(
    source_class: &str,
    diagnostics: &mut impl crate::bounded::VecSink<String>,
) -> Result<()> {
    match source_class {
        "profile" | "cli-override" | "default" | "environment" | "ledger" => Ok(()),
        other => {
            diagnostics.push_item(format!("unsupported-source-class:{other}"));
            Ok(())
        }
    }
}

pub(super) fn field_map(fields: &[Field]) -> Result<OrderedMap<String, Field>> {
    let mut output = OrderedMap::new();
    for field in fields {
        if output.insert(field.field.clone(), field.clone()).is_some() {
            return Err(MoltenError::invalid_harness(format!("duplicate effective field {}", field.field)));
        }
    }
    Ok(output)
}

pub(super) fn value(input: &Input, decision: &str, diagnostics: &[String], fields: &[Field]) -> Result<IoValue> {
    Ok(record("effective-config-readback-v1", vec![
        string(EFFECTIVE_CONFIG_SCHEMA),
        field_string("decision", decision),
        field_sequence("profile-refs", string_values(&input.profile_refs)?),
        record("release-mode", vec![bool_value(input.release_mode)]),
        field_sequence("fields", field_values(fields)?),
        field_sequence("diagnostics", string_values(diagnostics)?),
        field_sequence("caveats", string_values(&[EVIDENCE_ONLY_CAVEAT.to_string()])?),
    ]))
}

pub(super) fn diff_value(left: &Readback, right: &Readback, decision: &str, diagnostics: &[String]) -> Result<IoValue> {
    Ok(record("effective-config-diff-v1", vec![
        string(EFFECTIVE_CONFIG_DIFF_SCHEMA),
        field_string("decision", decision),
        field_string("left-ref", &left.fingerprint_ref),
        field_string("right-ref", &right.fingerprint_ref),
        field_sequence("diagnostics", string_values(diagnostics)?),
        field_sequence("caveats", string_values(&[EVIDENCE_ONLY_CAVEAT.to_string()])?),
    ]))
}

fn field_values(fields: &[Field]) -> Result<Vec<IoValue>> {
    fields
        .iter()
        .map(|field| {
            Ok(record("field", vec![
                field_string("name", &field.field),
                field_string("value", &field.value),
                field_string("selected-source-class", &field.selected_source_class),
                field_string("selected-source-ref", field.selected_source_ref.as_deref().unwrap_or(NONE_REF)),
                field_sequence("caveats", string_values(&field.caveats)?),
                field_sequence("traces", source_values(&field.traces)?),
            ]))
        })
        .collect()
}

fn source_values(sources: &[SourceInput]) -> Result<Vec<IoValue>> {
    sources
        .iter()
        .map(|source| {
            Ok(record("source", vec![
                field_string("field", &source.field),
                field_string("value", &source.value),
                field_string("source-class", &source.source_class),
                field_string("source-ref", source.source_ref.as_deref().unwrap_or(NONE_REF)),
                record("admitted-override", vec![bool_value(source.admitted_override)]),
                field_sequence("caveats", string_values(&source.caveats)?),
            ]))
        })
        .collect()
}

pub(super) fn record(label: &'static str, fields: Vec<IoValue>) -> IoValue {
    molten_preserves_shell::record(label, fields)
}

pub(super) fn field_string(label: &'static str, value: &str) -> IoValue {
    record(label, vec![string(value)])
}

pub(super) fn field_sequence(label: &'static str, values: Vec<IoValue>) -> IoValue {
    record(label, vec![molten_preserves_shell::sequence(values)])
}

pub(super) fn string(value: &str) -> IoValue {
    molten_preserves_shell::string(value)
}

pub(super) fn string_values(values: &[String]) -> Result<Vec<IoValue>> {
    ensure_diagnostic_bound(values.len())?;
    Ok(values.iter().map(|value| string(value)).collect())
}

fn bool_value(value: bool) -> IoValue {
    molten_preserves_shell::bool_value(value)
}

pub(super) fn validate_ref(reference: &str, label: &str) -> Result<()> {
    molten_preserves_shell::validate_content_ref(reference)
        .map_err(|error| MoltenError::invalid_harness(format!("invalid {label} ref {reference}: {error}")))
}

pub(super) fn validate_ref_with_diagnostics(
    reference: &str,
    label: &str,
    diagnostics: &mut impl crate::bounded::VecSink<String>,
) {
    if let Err(error) = validate_ref(reference, label) {
        diagnostics.push_item(format!("stale-ref:{label}:{reference}:{error}"));
    }
}

pub(super) fn validate_text(label: &str, value: &str) -> Result<()> {
    if value.trim().is_empty() {
        Err(MoltenError::invalid_harness(format!("{label} must not be empty")))
    } else {
        Ok(())
    }
}

pub(super) fn ensure_ref_bound(count: usize, label: &str) -> Result<()> {
    crate::bounded::ensure_count_at_most(count, MAX_PROFILE_REFS, label)
}

pub(super) fn ensure_source_bound(count: usize, label: &str) -> Result<()> {
    crate::bounded::ensure_count_at_most(count, MAX_SOURCES, label)
}

pub(super) fn ensure_field_bound(count: usize, label: &str) -> Result<()> {
    crate::bounded::ensure_count_at_most(count, MAX_FIELDS, label)
}

pub(super) fn ensure_caveat_bound(count: usize, label: &str) -> Result<()> {
    crate::bounded::ensure_count_at_most(count, MAX_CAVEATS, label)
}

pub(super) fn ensure_diagnostic_bound(count: usize) -> Result<()> {
    crate::bounded::ensure_count_at_most(count, MAX_DIAGNOSTICS, "effective config diagnostics")
}
