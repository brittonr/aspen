use super::super::*;

pub(in super::super) fn release_channel_admission_diagnostics(
    input: &ReleaseChannelAdmissionInput,
) -> Result<Vec<String>> {
    let mut diagnostics = Vec::new();
    let has_missing_evidence = [
        input.release_evidence_refs.as_slice(),
        input.policy_refs.as_slice(),
        input.provenance_refs.as_slice(),
        input.source_gate_refs.as_slice(),
        input.authority_refs.as_slice(),
        input.resource_refs.as_slice(),
    ]
    .iter()
    .any(|refs| refs.is_empty());
    if has_missing_evidence {
        push_bounded(
            &mut diagnostics,
            "release channel names are non-authority; bind release, policy, provenance, source-gate, authority, and resource evidence".to_string(),
            MAX_ARTIFACT_DIAGNOSTICS,
            "release channel admission diagnostics",
        )?;
    }
    push_missing_ref_diagnostic(&mut diagnostics, &input.release_evidence_refs, "release evidence")?;
    push_missing_ref_diagnostic(&mut diagnostics, &input.policy_refs, "policy evidence")?;
    push_missing_ref_diagnostic(&mut diagnostics, &input.provenance_refs, "provenance evidence")?;
    push_missing_ref_diagnostic(&mut diagnostics, &input.source_gate_refs, "source-gate evidence")?;
    push_missing_ref_diagnostic(&mut diagnostics, &input.authority_refs, "authority evidence")?;
    push_missing_ref_diagnostic(&mut diagnostics, &input.resource_refs, "resource evidence")?;
    Ok(diagnostics)
}

pub(in super::super) fn push_missing_ref_diagnostic(
    diagnostics: &mut impl molten_preserves_core::bounded::VecSink<String>,
    refs: &[String],
    label: &str,
) -> Result<()> {
    if refs.is_empty() {
        push_bounded(
            diagnostics,
            format!("release channel admission missing {label}"),
            MAX_ARTIFACT_DIAGNOSTICS,
            "release channel admission diagnostics",
        )?;
    }
    Ok(())
}

pub(in super::super) fn refs_sequence(refs: &[String]) -> IoValue {
    molten_preserves_shell::refs_sequence(refs)
}

pub(in super::super) fn optional_ref_value(value: Option<&str>) -> IoValue {
    molten_preserves_shell::optional_ref_value(value)
}

pub(in super::super) fn optional_string_value(value: Option<&str>) -> IoValue {
    molten_preserves_shell::optional_string_value(value)
}

pub(in super::super) fn parse_optional_ref_value(value: &RailValue) -> Result<Option<String>> {
    molten_preserves_shell::optional_content_ref_string(value, "optional ref")
}

pub(in super::super) fn parse_optional_string_value(value: &RailValue) -> Result<Option<String>> {
    molten_preserves_shell::parse_optional_string_value(value, "optional string")
}

pub(in super::super) fn record_string(value: &RailValue, label: &str) -> Result<String> {
    molten_preserves_shell::record_string_field(value, molten_preserves_shell::RecordField {
        record: label,
        field: label,
    })
}

pub(in super::super) fn record_ref(value: &RailValue, label: &str) -> Result<String> {
    molten_preserves_shell::record_content_ref_string(value, molten_preserves_shell::RecordField {
        record: label,
        field: label,
    })
}

pub(in super::super) fn record_optional_ref(value: &RailValue, label: &str) -> Result<Option<String>> {
    let value = value_to_iovalue(value);
    let record = simple_record(&value, label, 1)?;
    parse_optional_ref_value(&record[0])
}

pub(in super::super) fn record_optional_string(value: &RailValue, label: &str) -> Result<Option<String>> {
    let value = value_to_iovalue(value);
    let record = simple_record(&value, label, 1)?;
    parse_optional_string_value(&record[0])
}

pub(in super::super) fn record_ref_sequence(value: &RailValue, label: &str) -> Result<Vec<String>> {
    molten_preserves_shell::record_content_ref_strings(
        value,
        molten_preserves_shell::RecordField {
            record: label,
            field: label,
        },
        molten_preserves_core::bounded::Count::to_u64(MAX_ARTIFACT_REF_LIST, "artifact ref list bound")?,
    )
}

pub(in super::super) fn record_strings(value: &RailValue, label: &str) -> Result<Vec<String>> {
    let value = value_to_iovalue(value);
    let record = simple_record(&value, label, 1)?;
    let items = required_sequence(&record[0], label)?;
    ensure_count_at_most(items.len(), MAX_ARTIFACT_DIAGNOSTICS, label)?;
    let mut strings = Vec::with_capacity(items.len());
    for item in items.iter() {
        push_bounded(&mut strings, required_string(item, label)?, MAX_ARTIFACT_DIAGNOSTICS, label)?;
    }
    Ok(strings)
}

pub(in super::super) fn parse_ref_sequence_value(value: &RailValue, label: &str) -> Result<Vec<String>> {
    let items = required_sequence(value, label)?;
    ensure_count_at_most(items.len(), MAX_ARTIFACT_REF_LIST, label)?;
    let mut refs = Vec::with_capacity(items.len());
    for item in items.iter() {
        push_bounded(&mut refs, required_ref(item, label)?, MAX_ARTIFACT_REF_LIST, label)?;
    }
    Ok(refs)
}

pub(in super::super) fn checks_value(names: &[&str]) -> IoValue {
    molten_preserves_shell::passing_checks_value(names)
}

pub(in super::super) fn checks_value_from_pairs(checks: &[(&str, &str)]) -> IoValue {
    molten_preserves_shell::checks_value(checks)
}

pub(in super::super) fn parse_checks(value: &RailValue) -> Result<Vec<String>> {
    let parsed = molten_preserves_shell::parse_checks_record(
        value,
        molten_preserves_core::bounded::Count::to_u64(MAX_ARTIFACT_CHECKS, "artifact check bound")?,
        "artifact registry",
    )?;
    let mut names = Vec::with_capacity(parsed.len());
    for check in parsed {
        if check.status != "pass" && check.status != "fail" {
            return Err(Failure::invalid_harness(format!(
                "artifact registry check {} has status {}",
                check.name, check.status
            )));
        }
        push_bounded(&mut names, check.name, MAX_ARTIFACT_CHECKS, "artifact checks")?;
    }
    Ok(names)
}

pub(in super::super) fn require_check(checks: &[String], expected: &str, context: &str) -> Result<()> {
    molten_preserves_shell::require_check_name(checks, expected, molten_preserves_shell::FieldLabel(context))
}

pub(in super::super) fn require_schema(value: &RailValue, expected: &str, context: &str) -> Result<()> {
    molten_preserves_shell::require_schema_field(value, expected, molten_preserves_shell::FieldLabel(context))
}

pub(in super::super) fn simple_record<'a>(
    value: &'a IoValue,
    label: &str,
    arity: usize,
) -> Result<std::borrow::Cow<'a, preserves::Record<RailValue>>> {
    molten_preserves_shell::simple_record_fields(
        value,
        label,
        molten_preserves_core::bounded::Count::to_u64(arity, "record arity")?,
    )
}

pub(in super::super) fn required_sequence<'a>(
    value: &'a RailValue,
    field: &str,
) -> Result<std::borrow::Cow<'a, [RailValue]>> {
    match molten_preserves_shell::required_sequence_field(value, field)? {
        std::borrow::Cow::Borrowed(items) => Ok(std::borrow::Cow::Borrowed(items.as_slice())),
        std::borrow::Cow::Owned(items) => Ok(std::borrow::Cow::Owned(items)),
    }
}

pub(in super::super) fn required_string(value: &RailValue, field: &str) -> Result<String> {
    molten_preserves_shell::required_string_field(value, field)
}

pub(in super::super) fn required_ref(value: &RailValue, field: &str) -> Result<String> {
    molten_preserves_shell::required_content_ref_string(value, field)
}

pub(in super::super) fn required_u64(value: &RailValue, field: &str) -> Result<u64> {
    molten_preserves_shell::required_u64_field(value, field)
}

pub(in super::super) fn validate_name_view_input(input: &ArtifactNameViewInput) -> Result<()> {
    validate_pointer_kind(&input.view_kind)?;
    validate_non_empty(&input.name, "artifact name view name")?;
    validate_dependency_label(&input.scope, "artifact name view scope")?;
    validate_name_view_target_kind(&input.target_kind)?;
    validate_ref(&input.target_ref, "artifact name view target ref")?;
    validate_ref(&input.issuer_ref, "artifact name view issuer ref")?;
    validate_refs(&input.policy_refs, "artifact name view policy ref")?;
    validate_refs(&input.evidence_refs, "artifact name view evidence ref")?;
    validate_refs(&input.capability_refs, "artifact name view capability ref")?;
    if let Some(tombstone_ref) = input.tombstone_ref.as_ref() {
        validate_ref(tombstone_ref, "artifact name view tombstone ref")?;
    }
    Ok(())
}

pub(in super::super) fn validate_name_view_update_authority(input: &ArtifactNameViewInput) -> Result<()> {
    validate_name_view_input(input)?;
    ensure_non_empty(input.capability_refs.len(), "artifact name view capability refs")?;
    ensure_non_empty(input.policy_refs.len(), "artifact name view policy refs")
}

pub(in super::super) fn validate_name_view_target_kind(kind: &str) -> Result<()> {
    molten_preserves_shell::require_allowed_value(
        kind,
        &["artifact-ref", "artifact-set-ref"],
        molten_preserves_shell::FieldLabel("artifact name view target kind"),
    )
}

pub(in super::super) fn validate_name_resolution_input(input: &ArtifactNameResolutionInput) -> Result<()> {
    validate_pointer_kind(&input.view_kind)?;
    validate_non_empty(&input.name, "artifact name resolution name")?;
    if let Some(scope) = input.scope.as_ref() {
        validate_dependency_label(scope, "artifact name resolution scope")?;
    }
    validate_refs(&input.stale_view_refs, "artifact name resolution stale view ref")?;
    ensure_count_at_most(input.candidate_views.len(), MAX_ARTIFACT_RECORDS, "artifact name resolution candidates")
}

pub(in super::super) fn validate_name_use_input(input: &ArtifactNameUseInput) -> Result<()> {
    validate_non_empty(&input.operation, "artifact name use operation")?;
    if let Some(name) = input.name.as_ref() {
        validate_non_empty(name, "artifact name use name")?;
    }
    if let Some(exact_artifact_ref) = input.exact_artifact_ref.as_ref() {
        validate_ref(exact_artifact_ref, "artifact name use exact artifact ref")?;
    }
    if let Some(resolution_receipt_ref) = input.resolution_receipt_ref.as_ref() {
        validate_ref(resolution_receipt_ref, "artifact name use resolution receipt ref")?;
    }
    validate_refs(&input.policy_refs, "artifact name use policy ref")?;
    validate_refs(&input.provenance_refs, "artifact name use provenance ref")?;
    validate_refs(&input.capability_refs, "artifact name use capability ref")
}

pub(in super::super) fn scoped_name_view_key(scope: &str, name: &str) -> Result<String> {
    validate_dependency_label(scope, "artifact name view scope")?;
    validate_non_empty(name, "artifact name view name")?;
    Ok(format!("{scope}:{name}"))
}

pub(in super::super) fn name_view_update_refs(
    input: &ArtifactNameViewInput,
    view: &ArtifactNameView,
    pointer: &ArtifactNamePointer,
) -> Result<Vec<String>> {
    let mut refs = vec![
        view.view_ref.clone(),
        pointer.pointer_ref.clone(),
        pointer.receipt_ref.clone(),
        input.target_ref.clone(),
    ];
    push_bounded(&mut refs, input.issuer_ref.clone(), MAX_ARTIFACT_REF_LIST, "artifact name view refs")?;
    extend_cloned_bounded(&mut refs, &input.policy_refs, MAX_ARTIFACT_REF_LIST, "artifact name view refs")?;
    extend_cloned_bounded(&mut refs, &input.evidence_refs, MAX_ARTIFACT_REF_LIST, "artifact name view refs")?;
    extend_cloned_bounded(&mut refs, &input.capability_refs, MAX_ARTIFACT_REF_LIST, "artifact name view refs")?;
    if let Some(previous_view_ref) = view.previous_view_ref.as_ref() {
        push_bounded(&mut refs, previous_view_ref.clone(), MAX_ARTIFACT_REF_LIST, "artifact name view refs")?;
    }
    if let Some(tombstone_ref) = input.tombstone_ref.as_ref() {
        push_bounded(&mut refs, tombstone_ref.clone(), MAX_ARTIFACT_REF_LIST, "artifact name view refs")?;
    }
    Ok(sorted_unique(&refs))
}
