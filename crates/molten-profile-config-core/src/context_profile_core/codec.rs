use super::*;

pub(super) fn required_ref_diagnostics(requirements: &OperationRequirements, refs: &RefSet) -> Vec<String> {
    let mut diagnostics = Vec::new();
    if requirements.require_policy && refs.policy_refs.is_empty() {
        diagnostics.push(format!("missing-required-policy:{}", requirements.operation));
    }
    if requirements.require_authority && refs.authority_refs.is_empty() {
        diagnostics.push(format!("missing-required-authority:{}", requirements.operation));
    }
    if requirements.require_resource && refs.resource_refs.is_empty() {
        diagnostics.push(format!("missing-required-resource:{}", requirements.operation));
    }
    if requirements.require_evidence && refs.evidence_refs.is_empty() {
        diagnostics.push(format!("missing-required-evidence:{}", requirements.operation));
    }
    if requirements.require_retention && refs.retention_refs.is_empty() {
        diagnostics.push(format!("missing-required-retention:{}", requirements.operation));
    }
    diagnostics
}

pub(super) fn value(input: &Input, decision: &str, diagnostics: &[String]) -> Result<IoValue> {
    Ok(record("context-profile-v1", vec![
        string(CONTEXT_PROFILE_SCHEMA),
        field_string("decision", decision),
        field_string("profile-id", &input.profile_id),
        field_string("profile-tier", &input.profile_tier),
        ref_set_value("refs", &input.refs)?,
        field_sequence("allowed-operations", string_values(&input.allowed_operations)?),
        field_sequence("diagnostics", string_values(diagnostics)?),
        field_sequence("caveats", string_values(&caveats(&input.caveats))?),
    ]))
}

pub(super) struct ExpansionValueInput<'a> {
    pub(super) profile_ref: &'a str,
    pub(super) requirements: &'a OperationRequirements,
    pub(super) overrides: &'a OverrideInput,
    pub(super) expanded_refs: &'a RefSet,
    pub(super) decision: &'a str,
    pub(super) diagnostics: &'a [String],
}

pub(super) fn expansion_value(input: ExpansionValueInput<'_>) -> Result<IoValue> {
    let ExpansionValueInput {
        profile_ref,
        requirements,
        overrides,
        expanded_refs,
        decision,
        diagnostics,
    } = input;
    Ok(record("context-profile-expansion-v1", vec![
        string(CONTEXT_EXPANSION_SCHEMA),
        field_string("decision", decision),
        field_string("profile-ref", profile_ref),
        field_string("operation", &requirements.operation),
        requirement_value(requirements),
        ref_set_value("overrides", &override_ref_set(overrides))?,
        ref_set_value("expanded-refs", expanded_refs)?,
        field_sequence("diagnostics", string_values(diagnostics)?),
        field_sequence("caveats", string_values(&[EVIDENCE_ONLY_CAVEAT.to_string()])?),
    ]))
}

pub(super) fn requirement_value(requirements: &OperationRequirements) -> IoValue {
    record("requirements", vec![
        record("policy", vec![bool_value(requirements.require_policy)]),
        record("authority", vec![bool_value(requirements.require_authority)]),
        record("resource", vec![bool_value(requirements.require_resource)]),
        record("evidence", vec![bool_value(requirements.require_evidence)]),
        record("retention", vec![bool_value(requirements.require_retention)]),
    ])
}

pub(super) fn override_ref_set(overrides: &OverrideInput) -> RefSet {
    RefSet {
        policy_refs: overrides.policy_refs.clone(),
        capability_refs: Vec::new(),
        authority_refs: overrides.authority_refs.clone(),
        resource_refs: overrides.resource_refs.clone(),
        evidence_refs: overrides.evidence_refs.clone(),
        redaction_refs: Vec::new(),
        retention_refs: overrides.retention_refs.clone(),
    }
}

pub(super) fn caveats(caveats: &[String]) -> Vec<String> {
    let mut output = caveats.to_vec();
    output.push(EVIDENCE_ONLY_CAVEAT.to_string());
    output
}

pub(super) fn ref_set_value(label: &'static str, refs: &RefSet) -> Result<IoValue> {
    Ok(record(label, vec![
        field_sequence("policy", string_values(&refs.policy_refs)?),
        field_sequence("capability", string_values(&refs.capability_refs)?),
        field_sequence("authority", string_values(&refs.authority_refs)?),
        field_sequence("resource", string_values(&refs.resource_refs)?),
        field_sequence("evidence", string_values(&refs.evidence_refs)?),
        field_sequence("redaction", string_values(&refs.redaction_refs)?),
        field_sequence("retention", string_values(&refs.retention_refs)?),
    ]))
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

pub(super) fn bool_value(value: bool) -> IoValue {
    molten_preserves_shell::bool_value(molten_preserves_shell::BooleanAtom::from(value))
}

pub(super) fn validate_ref(reference: &str, label: &str) -> Result<()> {
    molten_preserves_shell::validate_content_ref(reference)
        .map_err(|error| MoltenError::invalid_harness(format!("invalid {label} ref {reference}: {error}")))
}

pub(super) fn validate_ref_list(label: &str, refs: &[String]) -> Result<()> {
    ensure_ref_bound(refs.len(), label)?;
    for reference in refs {
        validate_ref(reference, label)?;
    }
    Ok(())
}

pub(super) fn ref_list_diagnostics(label: &str, refs: &[String]) -> Result<Vec<String>> {
    ensure_ref_bound(refs.len(), label)?;
    let mut diagnostics = Vec::with_capacity(refs.len());
    for reference in refs {
        if let Err(error) = validate_ref(reference, label) {
            diagnostics.push(format!("stale-ref:{label}:{reference}:{error}"));
        }
    }
    Ok(diagnostics)
}

pub(super) fn validate_text(label: &str, value: &str) -> Result<()> {
    if value.trim().is_empty() {
        Err(MoltenError::invalid_harness(format!("{label} must not be empty")))
    } else {
        Ok(())
    }
}

pub(super) fn ensure_ref_bound(count: usize, label: &str) -> Result<()> {
    crate::bounded::ensure_count_at_most(count, MAX_REFS, label)
}

pub(super) fn ensure_scope_bound(count: usize, label: &str) -> Result<()> {
    crate::bounded::ensure_count_at_most(count, MAX_SCOPES, label)
}

pub(super) fn ensure_caveat_bound(count: usize, label: &str) -> Result<()> {
    crate::bounded::ensure_count_at_most(count, MAX_CAVEATS, label)
}

pub(super) fn ensure_diagnostic_bound(count: usize) -> Result<()> {
    crate::bounded::ensure_count_at_most(count, MAX_DIAGNOSTICS, "context diagnostics")
}
