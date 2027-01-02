type IoValue = preserves::IOValue;
type Result<T> = molten_node_host::error::Result<T>;

const RAFT_MEMBERSHIP_PREFLIGHT_SCHEMA: &str = "molten.raft-membership-preflight-receipt.v2";
const RAFT_MEMBERSHIP_COMMIT_SCHEMA: &str = "molten.raft-membership-commit-receipt.v2";
/// v2 receipts add `request-ref`; v1 receipts carry no request digest and never commit.
const RAFT_MEMBERSHIP_RECEIPT_LABEL: &str = "raft-membership-receipt-v2";
const RAFT_MEMBERSHIP_RECEIPT_V1_LABEL: &str = "raft-membership-receipt-v1";
const RAFT_MEMBERSHIP_RECEIPT_V1_FIELDS: usize = 10;
/// Upper bound on preflight diagnostics: the session scope, four canonical refs, ten evidence
/// categories and the requested role.
const MAX_PREFLIGHT_DIAGNOSTICS: usize = 16;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChangeRequest {
    pub group_ref: String,
    pub target_peer_ref: String,
    pub target_session_ref: String,
    pub requested_role: String,
    pub configuration_ref: String,
    pub peer_session_scope: String,
    pub authority_refs: Vec<String>,
    pub policy_refs: Vec<String>,
    pub resource_refs: Vec<String>,
    pub source_gate_refs: Vec<String>,
    pub provenance_refs: Vec<String>,
    pub compatibility_refs: Vec<String>,
    pub snapshot_refs: Vec<String>,
    pub replay_refs: Vec<String>,
    pub quorum_safety_refs: Vec<String>,
    pub operator_evidence_refs: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Receipt {
    pub decision: String,
    pub diagnostics: Vec<String>,
    pub value: IoValue,
    pub receipt_ref: String,
}

pub fn preflight(input: &ChangeRequest) -> Result<Receipt> {
    let mut diagnostics = Vec::with_capacity(MAX_PREFLIGHT_DIAGNOSTICS);
    if input.peer_session_scope != "raft-membership" {
        diagnostics.push("connected peer session is insufficient for membership admission".to_string());
    }
    for (label, reference) in [
        ("group", &input.group_ref),
        ("target peer", &input.target_peer_ref),
        ("target session", &input.target_session_ref),
        ("configuration", &input.configuration_ref),
    ] {
        if molten_preserves_shell::validate_content_ref(reference).is_err() {
            diagnostics.push(format!("membership {label} ref is not a canonical BLAKE3 content ref"));
        }
    }
    for (label, refs) in [
        ("authority", input.authority_refs.as_slice()),
        ("policy", input.policy_refs.as_slice()),
        ("resource", input.resource_refs.as_slice()),
        ("source-gate", input.source_gate_refs.as_slice()),
        ("provenance", input.provenance_refs.as_slice()),
        ("state-machine compatibility", input.compatibility_refs.as_slice()),
        ("snapshot readiness", input.snapshot_refs.as_slice()),
        ("replay readiness", input.replay_refs.as_slice()),
        ("quorum safety", input.quorum_safety_refs.as_slice()),
        ("operator evidence", input.operator_evidence_refs.as_slice()),
    ] {
        diagnostics.extend(missing_evidence_diagnostic(label, refs));
    }
    if !matches!(input.requested_role.as_str(), "voter" | "non-voter" | "learner") {
        diagnostics.push(format!("unsupported membership role {}", input.requested_role));
    }
    let decision = if diagnostics.is_empty() { "pass" } else { "deny" };
    let value = value(
        ReceiptHeader {
            schema: RAFT_MEMBERSHIP_PREFLIGHT_SCHEMA,
            decision,
        },
        &diagnostics,
        input,
    )?;
    let receipt_ref = molten_preserves_shell::canonical_hash(&value)?;
    debug_assert_eq!(decision == "pass", diagnostics.is_empty());
    debug_assert!(!receipt_ref.is_empty());
    Ok(Receipt {
        decision: decision.to_string(),
        diagnostics,
        value,
        receipt_ref,
    })
}

/// Commits only with the preflight receipt of this exact request: the receipt digest must match its
/// value, and its schema, group, target peer and session, role, configuration and quorum evidence
/// must equal what a fresh preflight of `input` produces. A passing receipt for another request is
/// never reusable.
// r[impl molten.runtime_spine.admission_and_capability_hardening]
pub fn commit(input: &ChangeRequest, preflight: &Receipt) -> Result<Receipt> {
    let mut diagnostics = Vec::new();
    if preflight.decision != "pass" {
        diagnostics.push("membership commit requires passing preflight receipt".to_string());
    }
    if molten_preserves_shell::canonical_hash(&preflight.value)? != preflight.receipt_ref {
        diagnostics.push("preflight receipt digest does not match its value".to_string());
    }
    let expected = crate::raft_membership_core::preflight(input)?;
    if expected.decision != "pass" {
        diagnostics.push("membership request does not pass preflight".to_string());
    }
    diagnostics.extend(binding_diagnostics(&preflight.value, &expected.value));
    if preflight.value != expected.value || preflight.receipt_ref != expected.receipt_ref {
        diagnostics.push("preflight receipt does not bind this exact membership request".to_string());
    }
    let decision = if diagnostics.is_empty() { "pass" } else { "deny" };
    let value = value(
        ReceiptHeader {
            schema: RAFT_MEMBERSHIP_COMMIT_SCHEMA,
            decision,
        },
        &diagnostics,
        input,
    )?;
    let receipt_ref = molten_preserves_shell::canonical_hash(&value)?;
    debug_assert_eq!(decision == "pass", diagnostics.is_empty());
    debug_assert!(!receipt_ref.is_empty());
    Ok(Receipt {
        decision: decision.to_string(),
        diagnostics,
        value,
        receipt_ref,
    })
}

fn missing_evidence_diagnostic(label: &str, refs: &[String]) -> Option<String> {
    refs.is_empty().then(|| format!("missing {label} evidence"))
}

/// Field-level diagnostics naming which bound request field a supplied preflight receipt disagrees
/// on.
fn binding_diagnostics(supplied: &IoValue, expected: &IoValue) -> Vec<String> {
    const RECEIPT_FIELDS: usize = 11;
    const BOUND_FIELDS: [(usize, &str); 8] = [
        (0, "schema"),
        (2, "group"),
        (3, "target peer"),
        (4, "target session"),
        (5, "requested role"),
        (6, "configuration"),
        (7, "quorum safety evidence"),
        (8, "request digest"),
    ];
    if supplied
        .collect_simple_record(RAFT_MEMBERSHIP_RECEIPT_V1_LABEL, Some(RAFT_MEMBERSHIP_RECEIPT_V1_FIELDS))
        .is_some()
    {
        return vec!["preflight receipt v1 lacks a request digest; re-run preflight".to_string()];
    }
    let Some(supplied_fields) = supplied.collect_simple_record(RAFT_MEMBERSHIP_RECEIPT_LABEL, Some(RECEIPT_FIELDS))
    else {
        return vec!["preflight receipt is not a raft membership receipt".to_string()];
    };
    let Some(expected_fields) = expected.collect_simple_record(RAFT_MEMBERSHIP_RECEIPT_LABEL, Some(RECEIPT_FIELDS))
    else {
        return vec!["expected preflight receipt is malformed".to_string()];
    };
    debug_assert_eq!(supplied_fields.fields_iter().count(), RECEIPT_FIELDS);
    debug_assert_eq!(expected_fields.fields_iter().count(), RECEIPT_FIELDS);
    BOUND_FIELDS
        .into_iter()
        .filter(|(index, _)| supplied_fields[*index] != expected_fields[*index])
        .map(|(_, label)| format!("preflight receipt {label} does not match the membership request"))
        .collect()
}

/// Canonical digest of every request field, including all evidence categories, so a receipt binds
/// the exact request it evaluated rather than only its group, peer and role.
// r[impl molten.runtime_spine.admission_and_capability_hardening]
fn request_ref(input: &ChangeRequest) -> Result<String> {
    molten_preserves_shell::canonical_hash(&molten_preserves_shell::record("raft-membership-request-v1", vec![
        field(molten_preserves_shell::FieldLabel("group-ref"), &input.group_ref),
        field(molten_preserves_shell::FieldLabel("target-peer-ref"), &input.target_peer_ref),
        field(molten_preserves_shell::FieldLabel("target-session-ref"), &input.target_session_ref),
        field(molten_preserves_shell::FieldLabel("requested-role"), &input.requested_role),
        field(molten_preserves_shell::FieldLabel("configuration-ref"), &input.configuration_ref),
        field(molten_preserves_shell::FieldLabel("peer-session-scope"), &input.peer_session_scope),
        list_field("authority-refs", &input.authority_refs),
        list_field("policy-refs", &input.policy_refs),
        list_field("resource-refs", &input.resource_refs),
        list_field("source-gate-refs", &input.source_gate_refs),
        list_field("provenance-refs", &input.provenance_refs),
        list_field("compatibility-refs", &input.compatibility_refs),
        list_field("snapshot-refs", &input.snapshot_refs),
        list_field("replay-refs", &input.replay_refs),
        list_field("quorum-safety-refs", &input.quorum_safety_refs),
        list_field("operator-evidence-refs", &input.operator_evidence_refs),
    ]))
}

struct ReceiptHeader<'a> {
    schema: &'a str,
    decision: &'a str,
}

fn value(header: ReceiptHeader<'_>, diagnostics: &[String], input: &ChangeRequest) -> Result<IoValue> {
    Ok(molten_preserves_shell::record(RAFT_MEMBERSHIP_RECEIPT_LABEL, vec![
        string(header.schema),
        field(molten_preserves_shell::FieldLabel("decision"), header.decision),
        field(molten_preserves_shell::FieldLabel("group-ref"), &input.group_ref),
        field(molten_preserves_shell::FieldLabel("target-peer-ref"), &input.target_peer_ref),
        field(molten_preserves_shell::FieldLabel("target-session-ref"), &input.target_session_ref),
        field(molten_preserves_shell::FieldLabel("requested-role"), &input.requested_role),
        field(molten_preserves_shell::FieldLabel("configuration-ref"), &input.configuration_ref),
        list_field("quorum-safety-refs", &input.quorum_safety_refs),
        field(molten_preserves_shell::FieldLabel("request-ref"), &request_ref(input)?),
        list_field("diagnostics", diagnostics),
        field(molten_preserves_shell::FieldLabel("boundary"), "peer-connectivity-is-not-membership"),
    ]))
}

fn field(label: molten_preserves_shell::FieldLabel<'static>, value: &str) -> IoValue {
    molten_preserves_shell::record(label.0, vec![string(value)])
}

fn list_field(label: &'static str, values: &[String]) -> IoValue {
    molten_preserves_shell::record(label, vec![molten_preserves_shell::sequence(values.iter().map(string).collect())])
}

fn string(value: impl AsRef<str>) -> IoValue {
    molten_preserves_shell::string(value)
}

#[cfg(test)]
mod tests;
