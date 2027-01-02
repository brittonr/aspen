use super::*;

#[path = "rkyv.rs"]
mod binary;
#[path = "invalidation.rs"]
mod evict;
mod fresh;
mod support;

use self::support::*;

struct KeySpec<'a> {
    operation: &'a str,
    input_label: &'a str,
}

const PURE_PASS: ValueSpec<'static> = ValueSpec {
    tier: TIER_PURE,
    status: STATUS_PASS,
};

fn key_input(spec: KeySpec<'_>, dependency_refs: &[String]) -> KeyInput {
    let deps = dependency_refs.to_vec();
    let input_ref = test_ref(spec.input_label);
    debug_assert!(!spec.operation.is_empty());
    debug_assert!(!input_ref.is_empty());
    KeyInput {
        operation: spec.operation.to_string(),
        version: "v1".to_string(),
        input_ref: input_ref.clone(),
        input_refs: vec![input_ref],
        dependency_closure_hash: canonical_hash(&record("test-closure", vec![refs_sequence(&deps)])).expect("closure"),
        dependency_refs: deps,
        handler_profile_ref: None,
        policy_refs: Vec::new(),
        capability_refs: Vec::new(),
        revocation_refs: Vec::new(),
        tool_ref: test_ref("tool"),
        tool_version: "test-v1".to_string(),
        assumption_refs: Vec::new(),
        ..KeyInput::default()
    }
}

fn cache_hit_validity_input<'a>(key: &'a Key, value: &'a Value) -> CacheHitValidityInput<'a> {
    CacheHitValidityInput {
        key,
        value,
        current_policy_refs: &key.policy_refs,
        current_policy_export_refs: &key.policy_export_refs,
        current_capability_refs: &key.capability_refs,
        current_revocation_refs: &key.revocation_refs,
        current_resource_refs: &key.resource_refs,
        current_handler_profile_ref: key.handler_profile_ref.as_deref(),
        current_provenance_refs: &key.provenance_refs,
        current_source_gate_refs: &key.source_gate_refs,
        current_retention_refs: &key.retention_refs,
        current_evidence_refs: &key.evidence_refs,
        compatibility_refs: &[],
        requested_dependency_refs: &[],
        expected_output_ref: None,
        semantic: true,
    }
}
