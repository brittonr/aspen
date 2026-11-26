//! Builders shared by the plugin shell tests.

use molten_catalog_upgrades_core::*;
use molten_preserves_core::model::*;

pub(super) fn test_ref(label: &str) -> String {
    crate::preserves_rail::content_ref_from_bytes(label.as_bytes())
}

pub(super) fn temp_dir(label: &str) -> std::path::PathBuf {
    crate::test_support::cleanup_stale_molten_temp_dirs();
    static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let id = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("molten-{label}-{}-{id}", std::process::id()));
    if dir.exists() {
        std::fs::remove_dir_all(&dir).expect("remove stale temp dir");
    }
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

pub(super) fn storage_contract(profile: &str, version: &str) -> plugin::PluginContract {
    let refs = [
        "storage-read-authority",
        "storage-resource",
        "effect-extension",
        "storage-error",
    ]
    .map(|label| vec![test_ref(label)]);
    let [authority_refs, resource_refs, effect_refs, error_refs] = &refs;
    let [descriptor_ref, input_schema_ref, output_schema_ref] = [
        "extension-storage-descriptor",
        "storage-input-schema",
        "storage-output-schema",
    ]
    .map(test_ref);
    let descriptor = plugin::PluginHostcallDescriptorInput {
        operation: "storage.read",
        descriptor_ref: &descriptor_ref,
        input_schema_ref: &input_schema_ref,
        output_schema_ref: &output_schema_ref,
        authority_refs,
        resource_refs,
        effect_manifest_refs: effect_refs,
        replay_class: "idempotent",
        error_class_refs: error_refs,
    };
    let [positive, negative, property] = [
        "extension-positive-suite",
        "extension-negative-suite",
        "extension-property-suite",
    ]
    .map(test_ref);
    let value = plugin::plugin_contract_value(&plugin::PluginContractInput {
        extension_id: "plugin-extension:storage",
        version,
        compatible_host_abi: plugin::PLUGIN_HOST_ABI_VERSION,
        lifecycle_callbacks: &["start".to_owned(), "health".to_owned()],
        hostcall_descriptors: &[descriptor],
        conformance: plugin::PluginConformanceInput {
            positive_suite_ref: &positive,
            negative_suite_ref: &negative,
            property_suite_ref: &property,
        },
        policy_refs: &[test_ref("extension-policy")],
        supply_chain_refs: &[test_ref("extension-supply")],
        production_profile: profile == plugin::PLUGIN_PROFILE_PRODUCTION,
    })
    .expect("contract value");
    plugin::parse_plugin_contract(&value).expect("parse contract")
}

pub(super) fn manifest_value_with_refs(extension_contract_refs: &[String]) -> PackedValue {
    plugin::plugin_manifest_value(&plugin::PluginManifestInput {
        plugin_id: "plugin:extension",
        artifact_ref: &test_ref("extension-artifact"),
        abi: plugin::PLUGIN_HOST_ABI_VERSION,
        lifecycle_callbacks: &["start".to_owned(), "health".to_owned(), "remove".to_owned()],
        effect_manifest_refs: &[test_ref("effect-extension")],
        hostcall_refs: &[plugin::storage_read_hostcall_ref()],
        schema_refs: &[test_ref("schema")],
        policy_refs: &[test_ref("policy")],
        resource_refs: &[test_ref("resource")],
        supply_chain_refs: &[test_ref("supply")],
        extension_contract_refs,
    })
    .expect("manifest with contract refs")
}

fn grant(manifest: &plugin::PluginManifest, contract: &plugin::PluginContract) -> plugin::PluginCapabilityGrant {
    let descriptor = &contract.hostcall_descriptors[0];
    let value = plugin::plugin_capability_grant_value(&plugin::PluginCapabilityGrantInput {
        plugin_ref: &manifest.plugin_ref,
        plugin_id: &manifest.plugin_id,
        manifest_ref: &manifest.manifest_ref,
        extension_contract_ref: Some(&contract.contract_ref),
        hostcall_descriptor_ref: &descriptor.descriptor_ref,
        operation: &descriptor.operation,
        input_schema_ref: &descriptor.input_schema_ref,
        output_schema_ref: &descriptor.output_schema_ref,
        resource_refs: &descriptor.resource_refs,
        resource_scope: &descriptor.resource_refs[0],
        effect_manifest_refs: &descriptor.effect_manifest_refs,
        effect_receipt_refs: &[test_ref("effect-receipt")],
        policy_refs: &manifest.policy_refs,
        issuer_ref: &test_ref("grant-issuer"),
        proof_refs: &[test_ref("grant-proof")],
        attenuation: plugin::PluginCapabilityGrantAttenuationInput {
            delegated_scope: &descriptor.resource_refs[0],
            current_delegation_depth: 0,
            max_delegation_depth: 2,
            budget_refs: &[test_ref("grant-budget")],
            valid_from_turn: 0,
            valid_until_turn: 16,
        },
        revocation_refs: &[],
        revoked: false,
        replay_class: &descriptor.replay_class,
    })
    .expect("grant value");
    plugin::parse_plugin_capability_grant(&value).expect("parse grant")
}

/// A passing contract hostcall receipt with a matching grant.
pub(super) fn grant_hostcall_value(manifest_value: &PackedValue, contract: &plugin::PluginContract) -> PackedValue {
    let manifest = plugin::parse_plugin_manifest(manifest_value).expect("manifest");
    let descriptor = &contract.hostcall_descriptors[0];
    plugin::plugin_hostcall_receipt_value(&plugin::HostcallReceiptInput {
        manifest_value,
        operation: &descriptor.operation,
        hostcall_ref: &descriptor.descriptor_ref,
        executor_receipt_ref: &test_ref("executor"),
        effect_receipt_ref: &test_ref("effect-receipt"),
        authority_refs: &descriptor.authority_refs,
        capability_grants: &[grant(&manifest, contract)],
        resource_refs: &descriptor.resource_refs,
        extension_contracts: core::slice::from_ref(contract),
        input_schema_ref: Some(&descriptor.input_schema_ref),
        output_schema_ref: Some(&descriptor.output_schema_ref),
        evaluation_turn: plugin::PLUGIN_INITIAL_TURN,
    })
    .expect("hostcall with grant")
}
