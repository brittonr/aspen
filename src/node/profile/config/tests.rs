//! Node profile resolution through the `IOValue` facade: the node config parses with the shell's
//! `parse_node_config`, receipts render as text, and every ref and failure matches the shell's
//! output before extraction.

#[path = "cases.rs"]
mod cases;

use self::cases::*;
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

/// `(label, decision, node config ref, resolution ref)` the shell produced before extraction.
const RESOLUTIONS: &[(&str, &str, &str, &str)] = &[
    (
        "backed",
        "pass",
        "blake3:1693d59b6bc3e7d5fc525f0e0cd51bc3f17915fe47770a0ef065effb2a362c19",
        "blake3:0f5a2ae77eb03c327bbbeab2b769732483c827e7b63447ff0dca50f65e0c3d07",
    ),
    (
        "development-override",
        "pass",
        "blake3:cb5bf0235c57bb4dc247c4b7ac5aa55083514809647558bd99b4aadb9eebb999",
        "blake3:4d4902c9be391d7ec7e381ae48552569528a06070e4ea6e0d64ce86d2f70330d",
    ),
    (
        "release-override",
        "deny",
        "blake3:1693d59b6bc3e7d5fc525f0e0cd51bc3f17915fe47770a0ef065effb2a362c19",
        "blake3:0a066ce14c72425e6a7d4587d4b4655d6a9be2f233b7ad36112e448bcb5d94c5",
    ),
    (
        "tampered",
        "deny",
        "blake3:6d1854c03c2669160f95ef2d8d98c7c4f199a8782530ca6384bf49bcf750b2e2",
        "blake3:e78702b7723971f3ca5f745dabb3ee9f91a4f9485c74a4fe350dfc750a1dd601",
    ),
    (
        "development-adapter-policy-override",
        "pass",
        "blake3:184e65a364c0cf68dfaf2a008560aad76ba05e63f67e2caa0d769b8d76571fc0",
        "blake3:b53c43ce5b5c7b841e07aa49b66982c5dc30d3411f13e1951755bcdb292974b1",
    ),
    (
        "release-policy-adapter-override",
        "deny",
        "blake3:1693d59b6bc3e7d5fc525f0e0cd51bc3f17915fe47770a0ef065effb2a362c19",
        "blake3:3c655c3ae373a97df954be5caae77cb4e72b5a692c4d5172862007ec50ea28dc",
    ),
    (
        "missing-adapters",
        "deny",
        "blake3:854630b7b9ab5ec3d6102e6465d571a28a0ddb038f8b708293be9aad0892006b",
        "blake3:b70279117fd17ce53e94e75c0f081e8a9581e5a7f42e331adab9f7d70f252c9c",
    ),
    (
        "local-default",
        "pass",
        "blake3:1693d59b6bc3e7d5fc525f0e0cd51bc3f17915fe47770a0ef065effb2a362c19",
        "blake3:e605dd04752fb9c4e41ac33d6fad14be97ea536af5a1f22f5cf56601619f6100",
    ),
];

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
    for ((label, resolved), (expected_label, decision, config_ref, resolution_ref)) in
        cases.into_iter().zip(RESOLUTIONS)
    {
        assert_eq!(label, *expected_label);
        let resolved = resolved.expect(label);
        assert_eq!(resolved.decision, *decision, "{label} decision");
        assert_eq!(resolved.config_ref, *config_ref, "{label} config");
        assert_eq!(resolved.resolution_ref, *resolution_ref, "{label} resolution");
        let config_bytes = crate::preserves_rail::canonical_hash(&resolved.config_value).expect("config ref");
        assert_eq!(config_bytes, *config_ref, "{label} config IOValue bytes");
        let resolution_bytes = crate::preserves_rail::canonical_hash(&resolved.resolution_value).expect("receipt ref");
        assert_eq!(resolution_bytes, *resolution_ref, "{label} resolution IOValue bytes");
    }
}

// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
#[test]
fn facade_rejections_render_the_pre_extraction_failures() {
    let expected = [
        ("bad-tier", "unsupported node profile tier bogus"),
        (
            "bad-identity",
            "invalid node profile identity ref blake3:short: invalid harness artifact: content ref",
        ),
        ("too-many-adapters", "node profile adapters count 24 exceeds maximum 16"),
        ("bad-adapter-name", "node adapter name bad name must use ascii alphanumeric, '-', or '_'"),
        ("local-no-adapters", "node config requires explicit adapter profiles"),
    ];
    let rejected = rejections();
    for (label, message) in expected {
        let (_, result) = rejected.iter().find(|(case, _)| *case == label).expect(label);
        let error = result.as_ref().expect_err(label);
        assert!(matches!(error, crate::error::Failure::InvalidHarness(_)), "{label} class");
        assert!(error.to_string().starts_with(&format!("invalid harness artifact: {message}")), "{label}: {error}");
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
