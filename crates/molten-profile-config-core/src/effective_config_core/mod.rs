mod selection;
#[cfg(test)]
mod tests;

use self::selection::*;

type IoValue = preserves::IOValue;
type Result<T> = molten_node_host::error::Result<T>;
type Failure = molten_node_host::error::Failure;
type OrderedMap<K, V> = std::collections::BTreeMap<K, V>;
type OrderedSet<T> = std::collections::BTreeSet<T>;

const EFFECTIVE_CONFIG_SCHEMA: &str = "molten.project.effective-config-readback.v1";
const EFFECTIVE_CONFIG_DIFF_SCHEMA: &str = "molten.project.effective-config-diff.v1";
const EFFECTIVE_CONFIG_AUTHORIZATION_SCHEMA: &str = "molten.project.effective-config-authorization-use.v1";
const DECISION_PASS: &str = "pass";
const DECISION_DENY: &str = "deny";
const NONE_REF: &str = "none";
/// Each field name can add a changed-value, a changed-source, and a changed-caveats diagnostic.
const DIAGNOSTICS_PER_CONFIG_FIELD: usize = 3;
const MAX_PROFILE_REFS: usize = 128;
const MAX_SOURCES: usize = 512;
const MAX_FIELDS: usize = 512;
const MAX_CAVEATS: usize = 128;
const MAX_DIAGNOSTICS: usize = 4096;
const SOURCE_PRECEDENCE_CLI: u8 = 50;
const SOURCE_PRECEDENCE_PROFILE: u8 = 40;
const SOURCE_PRECEDENCE_ENV: u8 = 30;
const SOURCE_PRECEDENCE_LEDGER: u8 = 20;
const SOURCE_PRECEDENCE_DEFAULT: u8 = 10;
const EVIDENCE_ONLY_CAVEAT: &str = "effective-config readbacks are evidence-only diagnostics and do not grant authority, policy admission, provenance trust, source-gate acceptance, resource rights, retention clearance, transport correctness, execution permission, deployment trust, or release eligibility";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceInput {
    pub field: String,
    pub value: String,
    pub source_class: String,
    pub source_ref: Option<String>,
    pub admitted_override: bool,
    pub caveats: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Input {
    pub profile_refs: Vec<String>,
    pub sources: Vec<SourceInput>,
    pub release_mode: bool,
    pub diagnostics: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Field {
    pub field: String,
    pub value: String,
    pub selected_source_class: String,
    pub selected_source_ref: Option<String>,
    pub caveats: Vec<String>,
    pub traces: Vec<SourceInput>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Readback {
    pub decision: String,
    pub diagnostics: Vec<String>,
    pub fields: Vec<Field>,
    pub fingerprint_ref: String,
    pub value: IoValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diff {
    pub decision: String,
    pub diagnostics: Vec<String>,
    pub diff_ref: String,
    pub value: IoValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthorizationUse {
    pub decision: String,
    pub diagnostics: Vec<String>,
    pub value: IoValue,
}

// r[impl molten.project.effective_config_readback.artifact]
// r[impl molten.project.effective_config_readback.source_trace]
// r[impl molten.project.effective_config_readback.cli_core]
// r[impl molten.project.effective_config_readback.evidence_only]
pub fn build_readback(input: &Input) -> Result<Readback> {
    crate::bounded::ensure_within::<MAX_PROFILE_REFS>(input.profile_refs.len(), "effective config profile refs")?;
    crate::bounded::ensure_within::<MAX_SOURCES>(input.sources.len(), "effective config sources")?;
    let mut diagnostics = input.diagnostics.clone();
    for profile_ref in &input.profile_refs {
        diagnostics
            .extend(stale_ref_diagnostic(profile_ref, molten_preserves_shell::FieldLabel("effective config profile")));
    }
    let (grouped, group_diagnostics) = group_sources(input)?;
    diagnostics.extend(group_diagnostics);
    let (fields, field_diagnostics) = select_fields(&grouped, input.release_mode)?;
    diagnostics.extend(field_diagnostics);
    diagnostics.sort();
    diagnostics.dedup();
    crate::bounded::ensure_within::<MAX_DIAGNOSTICS>(diagnostics.len(), "effective config diagnostics")?;
    let decision = if diagnostics.is_empty() {
        DECISION_PASS
    } else {
        DECISION_DENY
    };
    let value = value(input, decision, &diagnostics, &fields)?;
    let fingerprint_ref = molten_preserves_shell::canonical_hash(&value)?;
    debug_assert!(!fingerprint_ref.is_empty());
    debug_assert_eq!(decision == DECISION_PASS, diagnostics.is_empty());
    Ok(Readback {
        decision: decision.to_string(),
        diagnostics,
        fields,
        fingerprint_ref,
        value,
    })
}

pub fn explain(readback: &Readback) -> Result<String> {
    let mut lines = vec![format!(
        "effective-config ref={} decision={}",
        readback.fingerprint_ref, readback.decision
    )];
    for field in &readback.fields {
        lines.push(format!(
            "{}={} source={} ref={} caveats={}",
            field.field,
            field.value,
            field.selected_source_class,
            field.selected_source_ref.as_deref().unwrap_or(NONE_REF),
            field.caveats.join(",")
        ));
    }
    if !readback.diagnostics.is_empty() {
        lines.push(format!("diagnostics={}", readback.diagnostics.join("; ")));
    }
    lines.push(EVIDENCE_ONLY_CAVEAT.to_string());
    debug_assert!(lines.len() >= 2);
    debug_assert!(lines.last().is_some_and(|line| line == EVIDENCE_ONLY_CAVEAT));
    Ok(lines.join("\n"))
}

pub fn diff_readbacks(left: &Readback, right: &Readback) -> Result<Diff> {
    let left_fields = field_map(&left.fields)?;
    let right_fields = field_map(&right.fields)?;
    let mut names = OrderedSet::new();
    names.extend(left_fields.keys().cloned());
    names.extend(right_fields.keys().cloned());
    let mut diagnostics = Vec::with_capacity(names.len().saturating_mul(DIAGNOSTICS_PER_CONFIG_FIELD));
    for name in names {
        match (left_fields.get(&name), right_fields.get(&name)) {
            (Some(left), Some(right)) => {
                if left.value != right.value {
                    diagnostics.push(format!("changed-value:{name}"));
                }
                if left.selected_source_class != right.selected_source_class
                    || left.selected_source_ref != right.selected_source_ref
                {
                    diagnostics.push(format!("changed-source:{name}"));
                }
                if left.caveats != right.caveats {
                    diagnostics.push(format!("changed-caveats:{name}"));
                }
            }
            (Some(_), None) => diagnostics.push(format!("removed-field:{name}")),
            (None, Some(_)) => diagnostics.push(format!("added-field:{name}")),
            (None, None) => {}
        }
    }
    diagnostics.sort();
    diagnostics.dedup();
    let decision = if diagnostics.is_empty() {
        DECISION_PASS
    } else {
        DECISION_DENY
    };
    let value = diff_value(left, right, decision, &diagnostics)?;
    let diff_ref = molten_preserves_shell::canonical_hash(&value)?;
    debug_assert!(!diff_ref.is_empty());
    debug_assert_eq!(decision == DECISION_PASS, diagnostics.is_empty());
    Ok(Diff {
        decision: decision.to_string(),
        diagnostics,
        diff_ref,
        value,
    })
}

/// Inputs for evaluating whether an effective config readback ref is used as authorization.
#[derive(Debug, Clone, Copy)]
pub struct ReadbackAuthorizationInput<'a> {
    pub readback_ref: &'a str,
    pub requested_gate: &'a str,
    pub subsystem_evidence_refs: &'a [String],
}

pub fn evaluate_readback_authorization_use(input: ReadbackAuthorizationInput<'_>) -> Result<AuthorizationUse> {
    validate_ref(input.readback_ref, molten_preserves_shell::FieldLabel("effective config readback"))?;
    validate_text(molten_preserves_shell::FieldLabel("requested gate"), input.requested_gate)?;
    crate::bounded::ensure_within::<MAX_PROFILE_REFS>(input.subsystem_evidence_refs.len(), "subsystem evidence refs")?;
    let mut diagnostics = Vec::with_capacity(input.subsystem_evidence_refs.len().saturating_add(2));
    for reference in input.subsystem_evidence_refs {
        diagnostics.extend(stale_ref_diagnostic(reference, molten_preserves_shell::FieldLabel("subsystem evidence")));
    }
    diagnostics.push("effective-config-readback-is-evidence-only".to_string());
    if input.subsystem_evidence_refs.is_empty() {
        diagnostics.push(format!("missing-subsystem-evidence:{}", input.requested_gate));
    }
    diagnostics.sort();
    diagnostics.dedup();
    let value = record("effective-config-authorization-use-v1", vec![
        string(EFFECTIVE_CONFIG_AUTHORIZATION_SCHEMA),
        field_string(molten_preserves_shell::FieldLabel("decision"), DECISION_DENY),
        field_string(molten_preserves_shell::FieldLabel("readback-ref"), input.readback_ref),
        field_string(molten_preserves_shell::FieldLabel("requested-gate"), input.requested_gate),
        field_sequence("subsystem-evidence", string_values(input.subsystem_evidence_refs)?),
        field_sequence("diagnostics", string_values(&diagnostics)?),
        field_sequence("caveats", string_values(&[EVIDENCE_ONLY_CAVEAT.to_string()])?),
    ]);
    debug_assert!(!diagnostics.is_empty());
    debug_assert!(diagnostics.iter().any(|item| item == "effective-config-readback-is-evidence-only"));
    Ok(AuthorizationUse {
        decision: DECISION_DENY.to_string(),
        diagnostics,
        value,
    })
}

type GroupedSources = OrderedMap<String, Vec<SourceInput>>;

fn group_sources(input: &Input) -> Result<(GroupedSources, Vec<String>)> {
    let mut grouped = OrderedMap::<String, Vec<SourceInput>>::new();
    let mut diagnostics = Vec::with_capacity(input.sources.len());
    for source in &input.sources {
        diagnostics.extend(validate_source(source)?);
        grouped.entry(source.field.clone()).or_default().push(source.clone());
    }
    Ok((grouped, diagnostics))
}

fn validate_source(source: &SourceInput) -> Result<Vec<String>> {
    validate_text(molten_preserves_shell::FieldLabel("effective config field"), &source.field)?;
    validate_text(molten_preserves_shell::FieldLabel("effective config value"), &source.value)?;
    let mut diagnostics = Vec::new();
    diagnostics.extend(validate_source_class(&source.source_class));
    if let Some(source_ref) = source.source_ref.as_ref() {
        diagnostics.extend(stale_ref_diagnostic(source_ref, molten_preserves_shell::FieldLabel(&source.source_class)));
    } else if source.source_class != "default" {
        diagnostics.push(format!("missing-source-ref:{}:{}", source.field, source.source_class));
    }
    crate::bounded::ensure_within::<MAX_CAVEATS>(source.caveats.len(), "effective config source caveats")?;
    for caveat in &source.caveats {
        validate_text(molten_preserves_shell::FieldLabel("effective config caveat"), caveat)?;
    }
    Ok(diagnostics)
}

fn select_fields(
    grouped: &OrderedMap<String, Vec<SourceInput>>,
    release_mode: bool,
) -> Result<(Vec<Field>, Vec<String>)> {
    crate::bounded::ensure_within::<MAX_FIELDS>(grouped.len(), "effective config fields")?;
    let mut fields = Vec::with_capacity(grouped.len());
    let mut diagnostics = Vec::with_capacity(grouped.len());
    for (field, sources) in grouped {
        let (selected, source_diagnostics) = select_source(field, sources)?;
        diagnostics.extend(source_diagnostics);
        if release_mode && selected.source_class == "default" {
            diagnostics.push(format!("fixture-default-in-release:{field}"));
        }
        let caveats = merged_caveats(sources)?;
        fields.push(Field {
            field: field.clone(),
            value: selected.value.clone(),
            selected_source_class: selected.source_class.clone(),
            selected_source_ref: selected.source_ref.clone(),
            caveats,
            traces: sources.clone(),
        });
    }
    debug_assert_eq!(fields.len(), grouped.len());
    debug_assert!(fields.len() <= MAX_FIELDS);
    Ok((fields, diagnostics))
}
