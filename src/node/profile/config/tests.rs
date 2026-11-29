//! Node profile resolution through the `IOValue` facade: the node config parses with the shell's
//! `parse_node_config`, receipts render as text, and every ref and failure matches the shell's
//! output before extraction. The scenarios and captures are the kernel's own parity modules,
//! mounted here rather than copied.

#[path = "../../../../crates/molten-service-fsm-core/src/node/profile/tests/cases.rs"]
mod cases;
#[path = "../../../../crates/molten-service-fsm-core/src/node/profile/tests/goldens.rs"]
mod goldens;

// The kernel's `cases.rs` calls the kernel `node_adapter_binding` by its bare name.
use molten_service_fsm_core::node_runtime::*;

use self::cases::*;
use self::goldens::*;
use super::*;

type Result<T, E = crate::error::Failure> = core::result::Result<T, E>;

const TIER_DEVELOPMENT: &str = "development";
const TIER_PILOT: &str = "pilot";
const TIER_RELEASE: &str = "release";
const SOURCE_KIND_CHECKED_EXPORT: &str = "checked-export";
const SOURCE_KIND_NICKEL_SOURCE: &str = "nickel-source";
const LOCAL_FIXTURE_CAVEAT: &str = "local-fixture-config";
const OVERRIDE_STATE_ROOT_REF: &str = "state-root-ref";
const OVERRIDE_POLICY_REFS: &str = "policy-refs";
const OVERRIDE_ADAPTER_REFS: &str = "adapter-profile-refs";

/// The node config value of the required adapters, as the shell built it before extraction.
const REQUIRED_CONFIG_REF: &str = "blake3:1693d59b6bc3e7d5fc525f0e0cd51bc3f17915fe47770a0ef065effb2a362c19";

fn local_ref(label: &str) -> String {
    crate::preserves_rail::content_ref_from_bytes(label.as_bytes())
}

fn required_adapters() -> Vec<crate::node_runtime::NodeAdapterBinding> {
    crate::node_runtime::REQUIRED_RUNTIME_ADAPTERS
        .iter()
        .map(|adapter| {
            crate::node_runtime::node_adapter_binding(adapter, &local_ref(&format!("adapter-{adapter}")))
                .expect("adapter")
        })
        .collect()
}

fn refs(label: &str) -> Vec<String> {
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

fn input() -> BackedInput {
    BackedInput {
        identity_ref: local_ref("identity"),
        profile: sample(),
        overrides: Overrides::default(),
    }
}

fn local_input() -> LocalDefaultInput {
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

// r[verify molten.node_runtime.profile_backed_config]
// r[verify molten.node_runtime.profile_startup_receipt_binding]
#[test]
fn backed_builds_canonical_and_metadata_refs() {
    let resolved = resolve_backed(&input()).expect("profile resolution");
    assert_eq!(resolved.decision, "pass");
    assert_eq!(resolved.diagnostics, Vec::<String>::new());
    assert_eq!(resolved.profile_metadata_refs.len(), 2);
    let config = crate::node_runtime::parse_node_config(&resolved.config_value).expect("config parse");
    assert_eq!(config.config_ref, resolved.config_ref);
    assert_eq!(config.policy_refs, refs("policy"));
    assert!(
        crate::preserves_rail::to_text(&resolved.resolution_value)
            .expect("resolution text")
            .contains("node-profile-config-resolution-v1")
    );
}

// r[verify molten.node_runtime.profile_override_policy]
#[test]
fn development_records_allowed_override() {
    let mut with_override = input();
    with_override.profile.tier = TIER_DEVELOPMENT.to_string();
    let override_ref = local_ref("override-state-root");
    with_override.overrides.state_root_ref = Some(override_ref.clone());
    let resolved = resolve_backed(&with_override).expect("profile resolution");
    assert_eq!(resolved.decision, "pass");
    let accepted = format!("accepted-override:{OVERRIDE_STATE_ROOT_REF}={override_ref}");
    assert!(resolved.accepted_overrides.contains(&accepted));
    let config = crate::node_runtime::parse_node_config(&resolved.config_value).expect("config parse");
    assert_eq!(config.state_root_ref, override_ref);
}

// r[verify molten.node_runtime.local_default_config_caveat]
#[test]
fn local_default_is_fixture_scoped_and_not_release_evidence() {
    let local = resolve_local_default(&local_input()).expect("local resolution");
    assert_eq!(local.decision, "pass");
    assert!(local.diagnostics.iter().any(|diagnostic| diagnostic == LOCAL_FIXTURE_CAVEAT));
    assert!(
        crate::preserves_rail::to_text(&local.resolution_value)
            .expect("local resolution text")
            .contains(LOCAL_FIXTURE_CAVEAT)
    );
}

// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
#[test]
fn facade_resolutions_keep_their_pre_extraction_iovalue_refs() {
    let cases = resolutions();
    assert_eq!(cases.len(), RESOLUTIONS.len());
    for ((label, resolved), (expected_label, decision, config_ref, resolution_ref, profile_ref)) in
        cases.into_iter().zip(RESOLUTIONS)
    {
        assert_eq!(label, *expected_label);
        let resolved = resolved.expect(label);
        assert_eq!(resolved.decision, *decision, "{label} decision");
        assert_eq!(resolved.config_ref, *config_ref, "{label} config");
        assert_eq!(resolved.resolution_ref, *resolution_ref, "{label} resolution");
        assert_eq!(resolved.profile_metadata_refs, vec![profile_ref.to_string(), resolution_ref.to_string()]);
        let config_bytes = crate::preserves_rail::canonical_hash(&resolved.config_value).expect("config ref");
        assert_eq!(config_bytes, *config_ref, "{label} config IOValue bytes");
        let resolution_bytes = crate::preserves_rail::canonical_hash(&resolved.resolution_value).expect("receipt ref");
        assert_eq!(resolution_bytes, *resolution_ref, "{label} resolution IOValue bytes");
    }
}

// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
#[test]
fn facade_rejections_render_the_pre_extraction_failures() {
    let cases = rejections();
    assert_eq!(cases.len(), REJECTIONS.len());
    for ((label, result), (expected_label, message)) in cases.into_iter().zip(REJECTIONS) {
        assert_eq!(label, *expected_label);
        let error = result.expect_err(label);
        assert!(matches!(error, crate::error::Failure::InvalidHarness(_)), "{label} class");
        // The shell rendered its `InvalidHarness` failure with this prefix before extraction.
        assert_eq!(error.to_string(), format!("invalid harness artifact: {message}"), "{label} message");
    }
}

// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
#[test]
fn facade_required_adapter_value_keeps_its_pre_extraction_iovalue_ref() {
    let adapters = required_adapters();
    let input = crate::node_runtime::ConfigValueInput {
        identity_ref: &local_ref("identity"),
        state_root_ref: &local_ref("state-root"),
        adapters: &adapters,
        policy_refs: &refs("policy"),
        capability_refs: &refs("capability"),
        resource_refs: &refs("resource"),
        effect_profile_refs: &refs("effects"),
    };
    let value = crate::node_runtime::node_config_value(&input).expect("config value");
    assert_eq!(crate::preserves_rail::canonical_hash(&value).expect("config ref"), REQUIRED_CONFIG_REF);
    let empty = crate::node_runtime::ConfigValueInput { adapters: &[], ..input };
    let error = crate::node_runtime::node_config_value(&empty).expect_err("no adapters");
    assert_eq!(error.to_string(), "invalid harness artifact: node config requires explicit adapter profiles");
}
