use super::*;

pub(super) type IoValue = preserves::IOValue;
pub(super) type Result<T> = molten_node_host::error::Result<T>;
pub(super) type MoltenError = molten_node_host::error::Failure;
pub(super) type OrderedSet<T> = std::collections::BTreeSet<T>;

pub(super) const CONTEXT_PROFILE_SCHEMA: &str = "molten.operator.context-profile.v1";
pub(super) const CONTEXT_EXPANSION_SCHEMA: &str = "molten.operator.context-profile-expansion.v1";
pub(super) const CONTEXT_AUTHORIZATION_SCHEMA: &str = "molten.operator.context-profile-authorization-use.v1";
pub(super) const DECISION_PASS: &str = "pass";
pub(super) const DECISION_DENY: &str = "deny";
pub(super) const MAX_REFS: usize = 256;
pub(super) const MAX_SCOPES: usize = 128;
pub(super) const MAX_CAVEATS: usize = 128;
pub(super) const MAX_DIAGNOSTICS: usize = 4096;
pub(super) const EVIDENCE_ONLY_CAVEAT: &str = "operator context profiles are convenience and review evidence only; expanded refs must still pass subsystem authority, policy, resource, provenance, retention, source-gate, transport, mutation, and release gates";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RefSet {
    pub policy_refs: Vec<String>,
    pub capability_refs: Vec<String>,
    pub authority_refs: Vec<String>,
    pub resource_refs: Vec<String>,
    pub evidence_refs: Vec<String>,
    pub redaction_refs: Vec<String>,
    pub retention_refs: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Input {
    pub profile_id: String,
    pub profile_tier: String,
    pub refs: RefSet,
    pub allowed_operations: Vec<String>,
    pub caveats: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OperationRequirements {
    pub operation: String,
    pub require_policy: bool,
    pub require_authority: bool,
    pub require_resource: bool,
    pub require_evidence: bool,
    pub require_retention: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OverrideInput {
    pub policy_refs: Vec<String>,
    pub authority_refs: Vec<String>,
    pub resource_refs: Vec<String>,
    pub evidence_refs: Vec<String>,
    pub retention_refs: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Artifact {
    pub decision: String,
    pub diagnostics: Vec<String>,
    pub profile_ref: String,
    pub value: IoValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Expansion {
    pub decision: String,
    pub diagnostics: Vec<String>,
    pub profile_ref: String,
    pub expanded_refs: RefSet,
    pub expansion_ref: String,
    pub value: IoValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthorizationUse {
    pub decision: String,
    pub diagnostics: Vec<String>,
    pub value: IoValue,
}

// r[impl molten.operator_workflow.context_profile.artifact]
// r[impl molten.operator_workflow.context_profile.expansion]
// r[impl molten.operator_workflow.context_profile.overrides]
// r[impl molten.operator_workflow.context_profile.evidence_only]
pub fn build_artifact(input: &Input) -> Result<Artifact> {
    let mut diagnostics = Vec::new();
    validate(input, &mut diagnostics)?;
    diagnostics.sort();
    diagnostics.dedup();
    ensure_diagnostic_bound(diagnostics.len())?;
    let decision = if diagnostics.is_empty() {
        DECISION_PASS
    } else {
        DECISION_DENY
    };
    let value = value(input, decision, &diagnostics)?;
    let profile_ref = molten_preserves_shell::canonical_hash(&value)?;
    Ok(Artifact {
        decision: decision.to_string(),
        diagnostics,
        profile_ref,
        value,
    })
}

pub fn expand(profile: &Input, requirements: &OperationRequirements, overrides: &OverrideInput) -> Result<Expansion> {
    let profile_artifact = build_artifact(profile)?;
    let mut diagnostics = profile_artifact.diagnostics.clone();
    validate_requirements(requirements)?;
    validate_overrides(overrides, &mut diagnostics)?;
    if !profile.allowed_operations.iter().any(|operation| operation == &requirements.operation) {
        diagnostics.push(format!("unsupported-operation-scope:{}", requirements.operation));
    }
    let expanded_refs = merge_refs(profile, overrides, &mut diagnostics)?;
    validate_required_refs(requirements, &expanded_refs, &mut diagnostics);
    diagnostics.sort();
    diagnostics.dedup();
    ensure_diagnostic_bound(diagnostics.len())?;
    let decision = if diagnostics.is_empty() {
        DECISION_PASS
    } else {
        DECISION_DENY
    };
    let value = expansion_value(ExpansionValueInput {
        profile_ref: &profile_artifact.profile_ref,
        requirements,
        overrides,
        expanded_refs: &expanded_refs,
        decision,
        diagnostics: &diagnostics,
    })?;
    let expansion_ref = molten_preserves_shell::canonical_hash(&value)?;
    Ok(Expansion {
        decision: decision.to_string(),
        diagnostics,
        profile_ref: profile_artifact.profile_ref,
        expanded_refs,
        expansion_ref,
        value,
    })
}

pub fn evaluate_authorization_use(
    profile_ref: &str,
    requested_operation: &str,
    expanded_authority_refs: &[String],
) -> Result<AuthorizationUse> {
    validate_ref(profile_ref, "context profile")?;
    validate_text("requested operation", requested_operation)?;
    validate_ref_list("expanded authority", expanded_authority_refs)?;
    let mut diagnostics = vec!["context-profile-is-not-authority".to_string()];
    if expanded_authority_refs.is_empty() {
        diagnostics.push(format!("missing-expanded-authority:{requested_operation}"));
    }
    let value = record("context-profile-authorization-use-v1", vec![
        string(CONTEXT_AUTHORIZATION_SCHEMA),
        field_string("decision", DECISION_DENY),
        field_string("profile-ref", profile_ref),
        field_string("requested-operation", requested_operation),
        field_sequence("expanded-authority-refs", string_values(expanded_authority_refs)?),
        field_sequence("diagnostics", string_values(&diagnostics)?),
        field_sequence("caveats", string_values(&[EVIDENCE_ONLY_CAVEAT.to_string()])?),
    ]);
    Ok(AuthorizationUse {
        decision: DECISION_DENY.to_string(),
        diagnostics,
        value,
    })
}

pub(super) fn validate(input: &Input, diagnostics: &mut impl crate::bounded::VecSink<String>) -> Result<()> {
    validate_text("context profile id", &input.profile_id)?;
    validate_tier(&input.profile_tier, diagnostics)?;
    validate_ref_set(&input.refs, diagnostics)?;
    ensure_scope_bound(input.allowed_operations.len(), "allowed operations")?;
    let mut seen = OrderedSet::new();
    for operation in &input.allowed_operations {
        validate_text("allowed operation", operation)?;
        if !seen.insert(operation.clone()) {
            diagnostics.push_item(format!("duplicate-operation-scope:{operation}"));
        }
    }
    ensure_caveat_bound(input.caveats.len(), "context caveats")?;
    for caveat in &input.caveats {
        validate_text("context caveat", caveat)?;
    }
    Ok(())
}

pub(super) fn validate_tier(tier: &str, diagnostics: &mut impl crate::bounded::VecSink<String>) -> Result<()> {
    match tier {
        "local" | "pilot" | "release" => Ok(()),
        other => {
            diagnostics.push_item(format!("unsupported-profile-tier:{other}"));
            Ok(())
        }
    }
}

pub(super) fn validate_ref_set(refs: &RefSet, diagnostics: &mut impl crate::bounded::VecSink<String>) -> Result<()> {
    validate_ref_list_with_diagnostics("policy", &refs.policy_refs, diagnostics)?;
    validate_ref_list_with_diagnostics("capability", &refs.capability_refs, diagnostics)?;
    validate_ref_list_with_diagnostics("authority", &refs.authority_refs, diagnostics)?;
    validate_ref_list_with_diagnostics("resource", &refs.resource_refs, diagnostics)?;
    validate_ref_list_with_diagnostics("evidence", &refs.evidence_refs, diagnostics)?;
    validate_ref_list_with_diagnostics("redaction", &refs.redaction_refs, diagnostics)?;
    validate_ref_list_with_diagnostics("retention", &refs.retention_refs, diagnostics)
}

pub(super) fn validate_requirements(requirements: &OperationRequirements) -> Result<()> {
    validate_text("operation", &requirements.operation)
}

pub(super) fn validate_overrides(
    overrides: &OverrideInput,
    diagnostics: &mut impl crate::bounded::VecSink<String>,
) -> Result<()> {
    validate_ref_list_with_diagnostics("override policy", &overrides.policy_refs, diagnostics)?;
    validate_ref_list_with_diagnostics("override authority", &overrides.authority_refs, diagnostics)?;
    validate_ref_list_with_diagnostics("override resource", &overrides.resource_refs, diagnostics)?;
    validate_ref_list_with_diagnostics("override evidence", &overrides.evidence_refs, diagnostics)?;
    validate_ref_list_with_diagnostics("override retention", &overrides.retention_refs, diagnostics)
}

pub(super) fn merge_refs(
    profile: &Input,
    overrides: &OverrideInput,
    diagnostics: &mut impl crate::bounded::VecSink<String>,
) -> Result<RefSet> {
    if !overrides.policy_refs.is_empty() && !same_ref_set(&profile.refs.policy_refs, &overrides.policy_refs) {
        diagnostics.push_item("conflicting-policy-override".to_string());
    }
    if !overrides.authority_refs.is_empty() && !same_ref_set(&profile.refs.authority_refs, &overrides.authority_refs) {
        diagnostics.push_item("conflicting-authority-override".to_string());
    }
    if !overrides.resource_refs.is_empty() && !same_ref_set(&profile.refs.resource_refs, &overrides.resource_refs) {
        diagnostics.push_item("conflicting-resource-override".to_string());
    }
    // r[impl molten.runtime_spine.admission_and_capability_hardening]
    if !overrides.retention_refs.is_empty() && !same_ref_set(&profile.refs.retention_refs, &overrides.retention_refs) {
        diagnostics.push_item("conflicting-retention-override".to_string());
    }
    Ok(RefSet {
        policy_refs: merge_same_or(&profile.refs.policy_refs, &overrides.policy_refs),
        capability_refs: profile.refs.capability_refs.clone(),
        authority_refs: merge_same_or(&profile.refs.authority_refs, &overrides.authority_refs),
        resource_refs: merge_same_or(&profile.refs.resource_refs, &overrides.resource_refs),
        evidence_refs: merge_additive(&profile.refs.evidence_refs, &overrides.evidence_refs),
        redaction_refs: profile.refs.redaction_refs.clone(),
        retention_refs: merge_same_or(&profile.refs.retention_refs, &overrides.retention_refs),
    })
}

pub(super) fn merge_same_or(profile_refs: &[String], override_refs: &[String]) -> Vec<String> {
    if override_refs.is_empty() || same_ref_set(profile_refs, override_refs) {
        return profile_refs.to_vec();
    }
    override_refs.to_vec()
}

pub(super) fn merge_additive(profile_refs: &[String], override_refs: &[String]) -> Vec<String> {
    let mut refs = OrderedSet::new();
    refs.extend(profile_refs.iter().cloned());
    refs.extend(override_refs.iter().cloned());
    refs.into_iter().collect()
}

pub(super) fn same_ref_set(left: &[String], right: &[String]) -> bool {
    left.iter().collect::<OrderedSet<_>>() == right.iter().collect::<OrderedSet<_>>()
}
