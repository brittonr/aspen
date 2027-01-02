type IoValue = preserves::IOValue;
type Result<T> = molten_node_host::error::Result<T>;

const EXTERNAL_LIVE_PILOT_SCHEMA: &str = "molten.external-live-pilot-decision-v1";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Scope {
    pub allowed_workloads: Vec<String>,
    pub denied_workloads: Vec<String>,
    pub host_identity_refs: Vec<String>,
    pub rollback_triggers: Vec<String>,
    pub stop_conditions: Vec<String>,
    pub caveats: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecisionInput {
    pub scope: Scope,
    pub child_evidence_refs: Vec<String>,
    pub replay_refs: Vec<String>,
    pub network_diagnostic_refs: Vec<String>,
    pub resource_envelope_refs: Vec<String>,
    pub retention_review_refs: Vec<String>,
    pub freshness_tick: u64,
    pub max_freshness_tick: u64,
    pub diagnostics_within_threshold: bool,
    pub resource_within_threshold: bool,
    pub claims_broad_production: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecisionReceipt {
    pub decision: String,
    pub diagnostics: Vec<String>,
    pub value: IoValue,
    pub receipt_ref: String,
}

pub fn validate_decision(input: &DecisionInput) -> Result<DecisionReceipt> {
    let required = [
        ("allowed workload", input.scope.allowed_workloads.as_slice()),
        ("host identity", input.scope.host_identity_refs.as_slice()),
        ("rollback trigger", input.scope.rollback_triggers.as_slice()),
        ("stop condition", input.scope.stop_conditions.as_slice()),
        ("child evidence", input.child_evidence_refs.as_slice()),
        ("replay evidence", input.replay_refs.as_slice()),
        ("network diagnostics", input.network_diagnostic_refs.as_slice()),
        ("resource envelope", input.resource_envelope_refs.as_slice()),
        ("retention readback", input.retention_review_refs.as_slice()),
    ];
    let mut diagnostics = Vec::with_capacity(required.len().saturating_add(4));
    for (label, values) in required {
        diagnostics.extend(missing_required_diagnostic(label, values));
    }
    if input.freshness_tick > input.max_freshness_tick {
        diagnostics.push("pilot evidence is stale".to_string());
    }
    if !input.diagnostics_within_threshold {
        diagnostics.push("network diagnostics outside threshold".to_string());
    }
    if !input.resource_within_threshold {
        diagnostics.push("resource envelope breach".to_string());
    }
    if input.claims_broad_production {
        diagnostics.push("constrained pilot evidence cannot claim broad production readiness".to_string());
    }
    let decision = if diagnostics.is_empty() { "pass" } else { "deny" };
    let value = receipt_value(decision, &diagnostics, input);
    let receipt_ref = molten_preserves_shell::canonical_hash(&value)?;
    debug_assert!(!receipt_ref.is_empty());
    debug_assert_eq!(decision == "pass", diagnostics.is_empty());
    Ok(DecisionReceipt {
        decision: decision.to_string(),
        diagnostics,
        value,
        receipt_ref,
    })
}

pub fn evidence_bundle_members() -> &'static [&'static str] {
    &[
        "node-control-workflow",
        "service-exchange",
        "blob-ref-job",
        "coordination",
        "retention-readback",
        "replay",
        "network-diagnostics",
        "resource-envelope",
        "rollback-readiness",
    ]
}

fn missing_required_diagnostic(label: &str, values: &[String]) -> Option<String> {
    values.is_empty().then(|| format!("missing {label}"))
}

fn receipt_value(decision: &str, diagnostics: &[String], input: &DecisionInput) -> IoValue {
    molten_preserves_shell::record("external-live-pilot-decision-v1", vec![
        string(EXTERNAL_LIVE_PILOT_SCHEMA),
        field(molten_preserves_shell::FieldLabel("decision"), decision),
        list_field("allowed-workloads", &input.scope.allowed_workloads),
        list_field("denied-workloads", &input.scope.denied_workloads),
        list_field("host-identity-refs", &input.scope.host_identity_refs),
        list_field("child-evidence-refs", &input.child_evidence_refs),
        list_field("retention-review-refs", &input.retention_review_refs),
        list_field("diagnostics", diagnostics),
        field(
            molten_preserves_shell::FieldLabel("evidence-only"),
            "pilot-readback-does-not-grant-deployment-trust",
        ),
    ])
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
mod tests {
    use super::*;

    const CURRENT_TICK: u64 = 3;
    const MAX_TICK: u64 = 4;
    const STALE_TICK: u64 = 5;

    #[test]
    fn constrained_decision_passes_with_child_evidence() {
        let receipt = validate_decision(&base_input()).expect("pilot");
        assert_eq!(receipt.decision, "pass");
        assert!(evidence_bundle_members().contains(&"retention-readback"));
    }

    #[test]
    fn denies_stale_overbroad_or_resource_breached_claims() {
        let mut stale_input = base_input();
        stale_input.freshness_tick = STALE_TICK;
        stale_input.claims_broad_production = true;
        stale_input.diagnostics_within_threshold = false;
        stale_input.resource_within_threshold = false;
        let receipt = validate_decision(&stale_input).expect("pilot");
        assert_eq!(receipt.decision, "deny");
        assert!(receipt.diagnostics.iter().any(|diagnostic| diagnostic.contains("stale")));
        assert!(receipt.diagnostics.iter().any(|diagnostic| diagnostic.contains("resource")));
        assert!(receipt.diagnostics.iter().any(|diagnostic| diagnostic.contains("broad production")));
    }

    fn base_input() -> DecisionInput {
        DecisionInput {
            scope: Scope {
                allowed_workloads: vec!["node-control-status".to_string()],
                denied_workloads: vec!["destructive-retention".to_string()],
                host_identity_refs: vec![test_ref("host")],
                rollback_triggers: vec!["operator-stop".to_string()],
                stop_conditions: vec!["threshold-breach".to_string()],
                caveats: vec!["pilot-only".to_string()],
            },
            child_evidence_refs: vec![test_ref("child")],
            replay_refs: vec![test_ref("replay")],
            network_diagnostic_refs: vec![test_ref("network")],
            resource_envelope_refs: vec![test_ref("resource")],
            retention_review_refs: vec![test_ref("retention")],
            freshness_tick: CURRENT_TICK,
            max_freshness_tick: MAX_TICK,
            diagnostics_within_threshold: true,
            resource_within_threshold: true,
            claims_broad_production: false,
        }
    }

    fn test_ref(label: &str) -> String {
        molten_preserves_shell::canonical_hash(&molten_preserves_shell::record("pilot-test-ref", vec![string(label)]))
            .expect("test ref")
    }
}
