//! Node config values and adapter bindings: canonical bytes, explicit adapters and ref denials.

use molten_preserves_core::fault::*;

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

fn local_ref(label: &str) -> String {
    content_ref_from_bytes(label.as_bytes())
}

fn refs(label: &str) -> Vec<String> {
    vec![local_ref(label)]
}

fn required_adapters() -> Vec<NodeAdapterBinding> {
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

struct ConfigFixture {
    identity_ref: String,
    state_root_ref: String,
    adapters: Vec<NodeAdapterBinding>,
    policy_refs: Vec<String>,
    capability_refs: Vec<String>,
    resource_refs: Vec<String>,
    effect_profile_refs: Vec<String>,
}

impl ConfigFixture {
    fn new() -> Self {
        Self {
            identity_ref: local_ref("identity"),
            state_root_ref: local_ref("state-root"),
            adapters: required_adapters(),
            policy_refs: refs("policy"),
            capability_refs: refs("capability"),
            resource_refs: refs("resource"),
            effect_profile_refs: refs("effects"),
        }
    }

    fn value(&self) -> Result<PackedValue> {
        node_config_value(&ConfigValueInput {
            identity_ref: &self.identity_ref,
            state_root_ref: &self.state_root_ref,
            adapters: &self.adapters,
            policy_refs: &self.policy_refs,
            capability_refs: &self.capability_refs,
            resource_refs: &self.resource_refs,
            effect_profile_refs: &self.effect_profile_refs,
        })
    }
}

fn shell_message(result: Result<impl core::fmt::Debug>) -> String {
    let error = result.expect_err("denied");
    assert_eq!(error.failure_kind(), FailureKind::InvalidHarness);
    error.shell_display()
}

// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
#[test]
fn required_adapter_config_keeps_its_captured_identity() {
    let value = ConfigFixture::new().value().expect("config value");
    assert_eq!(canonical_hash(&value), "blake3:1693d59b6bc3e7d5fc525f0e0cd51bc3f17915fe47770a0ef065effb2a362c19");
    let fields = value.symbol_record_fields("node-config-v1", 9).expect("node config record");
    assert_eq!(fields[0], string(NODE_CONFIG_SCHEMA));
}

// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
#[test]
fn config_denies_missing_adapters_and_bad_refs_with_shell_messages() {
    let mut no_adapters = ConfigFixture::new();
    no_adapters.adapters.clear();
    assert_eq!(
        shell_message(no_adapters.value()),
        "invalid harness artifact: node config requires explicit adapter profiles"
    );
    let mut empty_identity = ConfigFixture::new();
    empty_identity.identity_ref.clear();
    assert_eq!(
        shell_message(empty_identity.value()),
        "invalid harness artifact: node config identity ref cannot be empty"
    );
    let mut bad_effects = ConfigFixture::new();
    bad_effects.effect_profile_refs = vec!["blake3:zz".to_string()];
    assert_eq!(
        shell_message(bad_effects.value()),
        "invalid harness artifact: node config effect profile ref must be a canonical blake3 content ref: invalid \
         harness artifact: content ref must be blake3:<64 lowercase hex chars>, got blake3:zz"
    );
}

// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
#[test]
fn adapters_require_a_plain_name_and_canonical_profile_ref() {
    let binding = node_adapter_binding(NodeAdapterBindingInput {
        name: "plugin-host",
        profile_ref: &local_ref("profile"),
    })
    .expect("binding");
    assert_eq!(binding.name, "plugin-host");
    assert_eq!(binding.profile_ref, local_ref("profile"));
    assert_eq!(
        shell_message(node_adapter_binding(NodeAdapterBindingInput {
            name: "",
            profile_ref: &local_ref("x"),
        })),
        "invalid harness artifact: node adapter name cannot be empty"
    );
    assert_eq!(
        shell_message(node_adapter_binding(NodeAdapterBindingInput {
            name: "bad name",
            profile_ref: &local_ref("x"),
        })),
        "invalid harness artifact: node adapter name bad name must use ascii alphanumeric, '-', or '_'"
    );
    assert_eq!(
        shell_message(node_adapter_binding(NodeAdapterBindingInput {
            name: "ledger",
            profile_ref: "",
        })),
        "invalid harness artifact: node adapter profile ref cannot be empty"
    );
}
