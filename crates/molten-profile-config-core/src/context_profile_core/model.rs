use super::*;

pub(super) type IoValue = preserves::IOValue;
pub(super) type Result<T> = molten_node_host::error::Result<T>;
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
    let mut diagnostics = validate(input)?;
    diagnostics.sort();
    diagnostics.dedup();
    crate::bounded::ensure_within::<MAX_DIAGNOSTICS>(diagnostics.len(), "context diagnostics")?;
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
    diagnostics.extend(validate_overrides(overrides)?);
    if !profile.allowed_operations.iter().any(|operation| operation == &requirements.operation) {
        diagnostics.push(format!("unsupported-operation-scope:{}", requirements.operation));
    }
    let (expanded_refs, merge_diagnostics) = merge_refs(profile, overrides)?;
    diagnostics.extend(merge_diagnostics);
    diagnostics.extend(required_ref_diagnostics(requirements, &expanded_refs));
    diagnostics.sort();
    diagnostics.dedup();
    crate::bounded::ensure_within::<MAX_DIAGNOSTICS>(diagnostics.len(), "context diagnostics")?;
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
    debug_assert!(!expansion_ref.is_empty());
    debug_assert_eq!(decision == DECISION_PASS, diagnostics.is_empty());
    Ok(Expansion {
        decision: decision.to_string(),
        diagnostics,
        profile_ref: profile_artifact.profile_ref,
        expanded_refs,
        expansion_ref,
        value,
    })
}

/// Inputs for evaluating whether a context profile ref is used as authorization.
#[derive(Debug, Clone, Copy)]
pub struct AuthorizationUseInput<'a> {
    pub profile_ref: &'a str,
    pub requested_operation: &'a str,
    pub expanded_authority_refs: &'a [String],
}

pub fn evaluate_authorization_use(input: AuthorizationUseInput<'_>) -> Result<AuthorizationUse> {
    validate_ref(input.profile_ref, molten_preserves_shell::FieldLabel("context profile"))?;
    validate_text(molten_preserves_shell::FieldLabel("requested operation"), input.requested_operation)?;
    validate_ref_list("expanded authority", input.expanded_authority_refs)?;
    let mut diagnostics = vec!["context-profile-is-not-authority".to_string()];
    if input.expanded_authority_refs.is_empty() {
        diagnostics.push(format!("missing-expanded-authority:{}", input.requested_operation));
    }
    let value = record("context-profile-authorization-use-v1", vec![
        string(CONTEXT_AUTHORIZATION_SCHEMA),
        field_string(molten_preserves_shell::FieldLabel("decision"), DECISION_DENY),
        field_string(molten_preserves_shell::FieldLabel("profile-ref"), input.profile_ref),
        field_string(molten_preserves_shell::FieldLabel("requested-operation"), input.requested_operation),
        field_sequence("expanded-authority-refs", string_values(input.expanded_authority_refs)?),
        field_sequence("diagnostics", string_values(&diagnostics)?),
        field_sequence("caveats", string_values(&[EVIDENCE_ONLY_CAVEAT.to_string()])?),
    ]);
    debug_assert!(!diagnostics.is_empty());
    debug_assert_eq!(diagnostics[0], "context-profile-is-not-authority");
    Ok(AuthorizationUse {
        decision: DECISION_DENY.to_string(),
        diagnostics,
        value,
    })
}

pub(super) fn validate(input: &Input) -> Result<Vec<String>> {
    validate_text(molten_preserves_shell::FieldLabel("context profile id"), &input.profile_id)?;
    let mut diagnostics = Vec::with_capacity(input.allowed_operations.len().saturating_add(1));
    diagnostics.extend(validate_tier(&input.profile_tier));
    diagnostics.extend(validate_ref_set(&input.refs)?);
    crate::bounded::ensure_within::<MAX_SCOPES>(input.allowed_operations.len(), "allowed operations")?;
    let mut seen = OrderedSet::new();
    for operation in &input.allowed_operations {
        validate_text(molten_preserves_shell::FieldLabel("allowed operation"), operation)?;
        if !seen.insert(operation.clone()) {
            diagnostics.push(format!("duplicate-operation-scope:{operation}"));
        }
    }
    crate::bounded::ensure_within::<MAX_CAVEATS>(input.caveats.len(), "context caveats")?;
    for caveat in &input.caveats {
        validate_text(molten_preserves_shell::FieldLabel("context caveat"), caveat)?;
    }
    Ok(diagnostics)
}

pub(super) fn validate_tier(tier: &str) -> Option<String> {
    match tier {
        "local" | "pilot" | "release" => None,
        other => Some(format!("unsupported-profile-tier:{other}")),
    }
}

pub(super) fn validate_ref_set(refs: &RefSet) -> Result<Vec<String>> {
    let lists = [
        ("policy", refs.policy_refs.as_slice()),
        ("capability", refs.capability_refs.as_slice()),
        ("authority", refs.authority_refs.as_slice()),
        ("resource", refs.resource_refs.as_slice()),
        ("evidence", refs.evidence_refs.as_slice()),
        ("redaction", refs.redaction_refs.as_slice()),
        ("retention", refs.retention_refs.as_slice()),
    ];
    let mut diagnostics = Vec::with_capacity(lists.len());
    for (label, list) in lists {
        diagnostics.extend(ref_list_diagnostics(label, list)?);
    }
    Ok(diagnostics)
}

pub(super) fn validate_requirements(requirements: &OperationRequirements) -> Result<()> {
    validate_text(molten_preserves_shell::FieldLabel("operation"), &requirements.operation)
}

pub(super) fn validate_overrides(overrides: &OverrideInput) -> Result<Vec<String>> {
    let lists = [
        ("override policy", overrides.policy_refs.as_slice()),
        ("override authority", overrides.authority_refs.as_slice()),
        ("override resource", overrides.resource_refs.as_slice()),
        ("override evidence", overrides.evidence_refs.as_slice()),
        ("override retention", overrides.retention_refs.as_slice()),
    ];
    let mut diagnostics = Vec::with_capacity(lists.len());
    for (label, list) in lists {
        diagnostics.extend(ref_list_diagnostics(label, list)?);
    }
    Ok(diagnostics)
}

pub(super) fn merge_refs(profile: &Input, overrides: &OverrideInput) -> Result<(RefSet, Vec<String>)> {
    let mut diagnostics = Vec::new();
    if !overrides.policy_refs.is_empty() && !same_ref_set(&profile.refs.policy_refs, &overrides.policy_refs) {
        diagnostics.push("conflicting-policy-override".to_string());
    }
    if !overrides.authority_refs.is_empty() && !same_ref_set(&profile.refs.authority_refs, &overrides.authority_refs) {
        diagnostics.push("conflicting-authority-override".to_string());
    }
    if !overrides.resource_refs.is_empty() && !same_ref_set(&profile.refs.resource_refs, &overrides.resource_refs) {
        diagnostics.push("conflicting-resource-override".to_string());
    }
    // r[impl molten.runtime_spine.admission_and_capability_hardening]
    if !overrides.retention_refs.is_empty() && !same_ref_set(&profile.refs.retention_refs, &overrides.retention_refs) {
        diagnostics.push("conflicting-retention-override".to_string());
    }
    let merged = RefSet {
        policy_refs: merge_same_or(&profile.refs.policy_refs, &overrides.policy_refs),
        capability_refs: profile.refs.capability_refs.clone(),
        authority_refs: merge_same_or(&profile.refs.authority_refs, &overrides.authority_refs),
        resource_refs: merge_same_or(&profile.refs.resource_refs, &overrides.resource_refs),
        evidence_refs: merge_additive(&profile.refs.evidence_refs, &overrides.evidence_refs),
        redaction_refs: profile.refs.redaction_refs.clone(),
        retention_refs: merge_same_or(&profile.refs.retention_refs, &overrides.retention_refs),
    };
    debug_assert_eq!(merged.capability_refs, profile.refs.capability_refs);
    debug_assert_eq!(merged.redaction_refs, profile.refs.redaction_refs);
    Ok((merged, diagnostics))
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
