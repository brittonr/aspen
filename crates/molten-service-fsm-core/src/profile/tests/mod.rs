//! Node profile resolution: backed, overridden, denied and local-default configs.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
mod cases;
mod goldens;
mod parity;

use super::*;

pub(super) fn local_ref(label: &str) -> String {
    content_ref_from_bytes(label.as_bytes())
}

pub(super) fn required_adapters() -> Vec<AdapterBinding> {
    REQUIRED_RUNTIME_ADAPTERS
        .iter()
        .map(|adapter| {
            node_adapter_binding(NodeAdapterBindingInput {
                name: adapter,
                profile_ref: &local_ref(&format!("adapter-{adapter}")),
            })
            .expect("adapter")
        })
        .collect()
}

pub(super) fn refs(label: &str) -> Vec<String> {
    vec![local_ref(label)]
}

fn sample() -> Checked {
    Checked {
        profile_ref: local_ref("node-profile"),
        actual_profile_ref: Some(local_ref("node-profile")),
        source_kind: SOURCE_KIND_CHECKED_EXPORT.to_string(),
        tier: TIER_PILOT.to_string(),
        schema_id: "molten.prod-ops.deployment-profile.v1".to_string(),
        schema_version: "1".to_string(),
        source_language: "nickel".to_string(),
        profile_identity: "pilot-node".to_string(),
        state_root_ref: local_ref("state-root"),
        adapters: required_adapters(),
        policy_refs: refs("policy"),
        capability_refs: refs("capability"),
        resource_refs: refs("resource"),
        effect_profile_refs: refs("effects"),
        overrideable_fields: vec![OVERRIDE_STATE_ROOT_REF.to_string()],
    }
}

pub(super) fn input() -> BackedInput {
    BackedInput {
        identity_ref: local_ref("identity"),
        profile: sample(),
        overrides: Overrides::default(),
    }
}

pub(super) fn local_input() -> LocalDefaultInput {
    LocalDefaultInput {
        identity_ref: local_ref("identity"),
        state_root_ref: local_ref("state-root"),
        adapters: required_adapters(),
        policy_refs: refs("policy"),
        capability_refs: refs("capability"),
        resource_refs: refs("resource"),
        effect_profile_refs: refs("effects"),
    }
}

/// The field of the `<node-config-v1 ...>` value at `index`.
fn config_field(resolved: &Resolved, index: usize) -> PackedValue {
    let fields = resolved.config_value.symbol_record_fields("node-config-v1", 9).expect("node config record");
    fields[index].clone()
}

fn has_diagnostic(resolved: &Resolved, expected: &str) -> bool {
    resolved.diagnostics.iter().any(|diagnostic| diagnostic == expected)
}

// r[verify molten.node_runtime.profile_backed_config]
// r[verify molten.node_runtime.profile_startup_receipt_binding]
// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
#[test]
fn backed_builds_canonical_and_metadata_refs() {
    let resolved = resolve_backed(&input()).expect("profile resolution");
    assert_eq!(resolved.decision, DECISION_PASS);
    assert_eq!(resolved.diagnostics, Vec::<String>::new());
    assert_eq!(resolved.profile_metadata_refs, vec![local_ref("node-profile"), resolved.resolution_ref.clone()]);
    assert_eq!(canonical_hash(&resolved.config_value), resolved.config_ref);
    assert_eq!(config_field(&resolved, 4), record("policy", vec![refs_sequence(&refs("policy"))]));
    let resolution = resolved.resolution_value.symbol_record_fields("node-profile-config-resolution-v1", 9);
    assert!(resolution.is_some());
}

// r[verify molten.node_runtime.profile_override_policy]
// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
#[test]
fn development_records_allowed_override() {
    let mut with_override = input();
    with_override.profile.tier = TIER_DEVELOPMENT.to_string();
    let override_ref = local_ref("override-state-root");
    with_override.overrides.state_root_ref = Some(override_ref.clone());
    let resolved = resolve_backed(&with_override).expect("profile resolution");
    assert_eq!(resolved.decision, DECISION_PASS);
    let accepted = format!("accepted-override:{OVERRIDE_STATE_ROOT_REF}={override_ref}");
    assert_eq!(resolved.accepted_overrides, vec![accepted]);
    assert_eq!(config_field(&resolved, 2), record("state-root", vec![string(&override_ref)]));
}

// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
#[test]
fn release_denies_invariant_weakening_override() {
    let mut with_override = input();
    with_override.profile.tier = TIER_RELEASE.to_string();
    with_override.overrides.state_root_ref = Some(local_ref("override-state-root"));
    let resolved = resolve_backed(&with_override).expect("profile resolution");
    assert_eq!(resolved.decision, DECISION_DENY);
    assert!(has_diagnostic(&resolved, &format!("denied-profile-override:{OVERRIDE_STATE_ROOT_REF}")));
    assert_eq!(config_field(&resolved, 2), record("state-root", vec![string(local_ref("state-root"))]));
}

// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
#[test]
fn resolution_denies_tampered_ref_runtime_nickel_and_unsupported_adapter() {
    let mut bad = input();
    bad.profile.actual_profile_ref = Some(local_ref("tampered-node-profile"));
    bad.profile.source_kind = SOURCE_KIND_NICKEL_SOURCE.to_string();
    bad.profile.adapters.push(
        node_adapter_binding(NodeAdapterBindingInput {
            name: "unsupported-adapter",
            profile_ref: &local_ref("unsupported-adapter"),
        })
        .expect("unsupported shape ok"),
    );
    let resolved = resolve_backed(&bad).expect("profile resolution");
    assert_eq!(resolved.decision, DECISION_DENY);
    assert!(resolved.diagnostics.iter().any(|diagnostic| diagnostic.starts_with("profile-ref-mismatch")));
    assert!(has_diagnostic(&resolved, "runtime-nickel-evaluation-denied:startup-consumes-checked-exports"));
    assert!(has_diagnostic(&resolved, "unsupported-node-adapter-profile:unsupported-adapter"));
}

// r[verify molten.node_runtime.local_default_config_caveat]
// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
#[test]
fn local_default_is_fixture_scoped_and_not_release_evidence() {
    let local = resolve_local_default(&local_input()).expect("local resolution");
    assert_eq!(local.decision, DECISION_PASS);
    assert_eq!(local.diagnostics, vec![LOCAL_FIXTURE_CAVEAT.to_string()]);
    let fields = local.resolution_value.symbol_record_fields("node-profile-config-resolution-v1", 9);
    let caveats = fields.expect("resolution record")[8].clone();
    let expected = record("caveats", vec![refs_sequence(&[LOCAL_FIXTURE_CAVEAT, EVIDENCE_ONLY_CAVEAT])]);
    assert_eq!(caveats, expected);
}

// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
#[test]
fn try_map_values_converts_both_values_and_keeps_the_rest() {
    let resolved = resolve_local_default(&local_input()).expect("local resolution");
    let mapped = resolved.clone().try_map_values(|value| Ok::<_, ()>(canonical_hash(&value))).expect("mapped");
    assert_eq!(mapped.config_value, resolved.config_ref);
    assert_eq!(mapped.resolution_value, resolved.resolution_ref);
    assert_eq!(mapped.profile_metadata_refs, resolved.profile_metadata_refs);
    assert_eq!(resolved.try_map_values(|_| Err::<(), _>("denied")), Err("denied"));
}
