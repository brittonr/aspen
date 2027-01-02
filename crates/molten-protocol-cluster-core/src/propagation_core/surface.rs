type IoValue = preserves::IOValue;
type Result<T> = molten_node_host::error::Result<T>;

const EVENTUAL_SURFACE_SCHEMA: &str = "molten.eventual-surface-manifest.v1";
const EVENTUAL_SURFACE_RECEIPT_SCHEMA: &str = "molten.eventual-surface-receipt.v1";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EventualManifest {
    pub scope: String,
    pub carrier: String,
    pub payload_schema: String,
    pub idempotency_key_ref: String,
    pub merge_law: String,
    pub tombstone_policy: String,
    pub anti_entropy_policy: String,
    pub replay_evidence_refs: Vec<String>,
    pub authority_refs: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EventualInput {
    pub manifest: EventualManifest,
    pub delivered_refs: Vec<String>,
    pub merged_refs: Vec<String>,
    pub missing_refs: Vec<String>,
    pub live_timing_observed: bool,
    pub claims_authority: bool,
    pub receiver_verified_import: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EventualReceipt {
    pub decision: String,
    pub diagnostics: Vec<String>,
    pub value: IoValue,
    pub receipt_ref: String,
}

pub fn eventual_manifest_value(manifest: &EventualManifest) -> IoValue {
    molten_preserves_shell::record("eventual-surface-manifest-v1", vec![
        string(EVENTUAL_SURFACE_SCHEMA),
        field(molten_preserves_shell::FieldLabel("scope"), &manifest.scope),
        field(molten_preserves_shell::FieldLabel("carrier"), &manifest.carrier),
        field(molten_preserves_shell::FieldLabel("payload-schema"), &manifest.payload_schema),
        field(molten_preserves_shell::FieldLabel("idempotency-key-ref"), &manifest.idempotency_key_ref),
        field(molten_preserves_shell::FieldLabel("merge-law"), &manifest.merge_law),
        field(molten_preserves_shell::FieldLabel("tombstone-policy"), &manifest.tombstone_policy),
        field(molten_preserves_shell::FieldLabel("anti-entropy-policy"), &manifest.anti_entropy_policy),
        list_field("replay-evidence-refs", &manifest.replay_evidence_refs),
        list_field("authority-refs", &manifest.authority_refs),
    ])
}

pub fn validate_eventual(input: &EventualInput) -> Result<EventualReceipt> {
    let mut diagnostics = Vec::new();
    if input.manifest.merge_law != "lww" && input.manifest.merge_law != "orset" {
        diagnostics.push("missing deterministic merge law".to_string());
    }
    if input.manifest.tombstone_policy == "none" && !input.missing_refs.is_empty() {
        diagnostics.push("stale tombstone without retention policy".to_string());
    }
    if input.live_timing_observed && input.manifest.replay_evidence_refs.is_empty() {
        diagnostics.push("unrecorded live timing cannot satisfy deterministic pass gates".to_string());
    }
    if input.claims_authority {
        diagnostics.push("propagation surface is not consensus or authority".to_string());
    }
    if !input.receiver_verified_import && !input.delivered_refs.is_empty() {
        diagnostics.push("remote sync import requires receiver-side verification".to_string());
    }
    let decision = if diagnostics.is_empty() { "pass" } else { "deny" };
    let value = receipt_value(decision, &diagnostics, input);
    let receipt_ref = molten_preserves_shell::canonical_hash(&value)?;
    debug_assert_eq!(decision == "pass", diagnostics.is_empty());
    debug_assert!(!receipt_ref.is_empty());
    Ok(EventualReceipt {
        decision: decision.to_string(),
        diagnostics,
        value,
        receipt_ref,
    })
}

pub fn anti_entropy_status_assertion(input: &EventualInput) -> IoValue {
    molten_preserves_shell::record("eventual-surface-status-v1", vec![
        field(molten_preserves_shell::FieldLabel("scope"), &input.manifest.scope),
        list_field("delivered-refs", &input.delivered_refs),
        list_field("merged-refs", &input.merged_refs),
        list_field("missing-refs", &input.missing_refs),
        field(
            molten_preserves_shell::FieldLabel("authoritative"),
            if input.claims_authority { "false-denied" } else { "no" },
        ),
    ])
}

fn receipt_value(decision: &str, diagnostics: &[String], input: &EventualInput) -> IoValue {
    molten_preserves_shell::record("eventual-surface-receipt-v1", vec![
        string(EVENTUAL_SURFACE_RECEIPT_SCHEMA),
        field(molten_preserves_shell::FieldLabel("decision"), decision),
        field(molten_preserves_shell::FieldLabel("scope"), &input.manifest.scope),
        field(molten_preserves_shell::FieldLabel("carrier"), &input.manifest.carrier),
        list_field("delivered-refs", &input.delivered_refs),
        list_field("merged-refs", &input.merged_refs),
        list_field("diagnostics", diagnostics),
        field(molten_preserves_shell::FieldLabel("boundary"), "propagation-not-consensus-or-authority"),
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

    #[test]
    fn eventual_passes_with_replayable_merge_law() {
        let input = base_input("lww");
        let receipt = validate_eventual(&input).expect("surface");
        assert_eq!(receipt.decision, "pass");
        assert!(
            molten_preserves_shell::to_text(&anti_entropy_status_assertion(&input))
                .expect("status")
                .contains("delivered-refs")
        );
    }

    #[test]
    fn eventual_denies_unrecorded_live_authority_claims() {
        let mut input = base_input("none");
        input.live_timing_observed = true;
        input.receiver_verified_import = false;
        input.claims_authority = true;
        input.manifest.replay_evidence_refs.clear();
        input.missing_refs = vec![test_ref("missing")];
        let receipt = validate_eventual(&input).expect("surface");
        assert_eq!(receipt.decision, "deny");
        assert!(receipt.diagnostics.iter().any(|diagnostic| diagnostic.contains("merge law")));
        assert!(receipt.diagnostics.iter().any(|diagnostic| diagnostic.contains("live timing")));
        assert!(receipt.diagnostics.iter().any(|diagnostic| diagnostic.contains("not consensus")));
    }

    fn base_input(merge_law: &str) -> EventualInput {
        EventualInput {
            manifest: EventualManifest {
                scope: "topic:services".to_string(),
                carrier: "iroh-gossip".to_string(),
                payload_schema: "service-ready".to_string(),
                idempotency_key_ref: test_ref("operation"),
                merge_law: merge_law.to_string(),
                tombstone_policy: "retain-tombstones".to_string(),
                anti_entropy_policy: "pull-missing".to_string(),
                replay_evidence_refs: vec![test_ref("replay")],
                authority_refs: vec![test_ref("authority")],
            },
            delivered_refs: vec![test_ref("delivered")],
            merged_refs: vec![test_ref("merged")],
            missing_refs: Vec::new(),
            live_timing_observed: false,
            claims_authority: false,
            receiver_verified_import: true,
        }
    }

    fn test_ref(label: &str) -> String {
        molten_preserves_shell::canonical_hash(&molten_preserves_shell::record("surface-test-ref", vec![string(label)]))
            .expect("test ref")
    }
}
