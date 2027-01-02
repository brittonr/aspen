//! Deterministic builders shared by the plugin kernel tests; the same inputs the base-checkout
//! parity capture used.

use molten_preserves_core::model::*;

use crate::extension::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

pub(super) fn r(label: &str) -> String {
    molten_preserves_core::build::content_ref_from_bytes(label.as_bytes())
}

pub(super) fn s(values: &[&str]) -> Vec<String> {
    values.iter().map(|value| (*value).to_owned()).collect()
}

pub(super) fn hash(value: &PackedValue) -> String {
    molten_preserves_core::build::canonical_hash(value)
}

pub(super) struct ManifestSpec<'a> {
    pub(super) plugin_id: &'a str,
    pub(super) artifact_ref: &'a str,
    pub(super) effect: &'a str,
}

#[derive(Clone, Copy)]
pub(super) struct ContractSpec<'a> {
    pub(super) version: &'a str,
    pub(super) operation: &'a str,
}

pub(super) struct PrimitiveSpec<'a> {
    pub(super) operation: &'a str,
    pub(super) hostcall_ref: &'a str,
}

pub(super) fn manifest(spec: ManifestSpec<'_>, contracts: &[String]) -> PackedValue {
    plugin_manifest_value(&PluginManifestInput {
        plugin_id: spec.plugin_id,
        artifact_ref: spec.artifact_ref,
        abi: PLUGIN_HOST_ABI_VERSION,
        lifecycle_callbacks: &s(&["init", "start", "health", "stop", "remove"]),
        effect_manifest_refs: &[r(spec.effect)],
        hostcall_refs: &[storage_read_hostcall_ref()],
        schema_refs: &[r("schema")],
        policy_refs: &[r("policy")],
        resource_refs: &[r("resource")],
        supply_chain_refs: &[r("supply")],
        extension_contract_refs: contracts,
    })
    .expect("manifest")
}

pub(super) fn parsed(value: &PackedValue) -> PluginManifest {
    parse_plugin_manifest(value).expect("parse manifest")
}

fn descriptor_input<'a>(refs: &'a [String; 7], operation: &'a str) -> PluginHostcallDescriptorInput<'a> {
    PluginHostcallDescriptorInput {
        operation,
        descriptor_ref: &refs[0],
        input_schema_ref: &refs[1],
        output_schema_ref: &refs[2],
        authority_refs: core::slice::from_ref(&refs[3]),
        resource_refs: core::slice::from_ref(&refs[4]),
        effect_manifest_refs: core::slice::from_ref(&refs[5]),
        replay_class: "idempotent",
        error_class_refs: core::slice::from_ref(&refs[6]),
    }
}

/// The storage contract with one `spec.operation` descriptor.
pub(super) fn contract(is_production: bool, spec: ContractSpec<'_>) -> PluginContract {
    let refs = [
        r(&format!("{}-descriptor", spec.operation)),
        r("input-schema"),
        r("output-schema"),
        r("authority"),
        r("resource"),
        r("effect-extension"),
        r("error"),
    ];
    let value = plugin_contract_value(&PluginContractInput {
        extension_id: "plugin-extension:storage",
        version: spec.version,
        compatible_host_abi: PLUGIN_HOST_ABI_VERSION,
        lifecycle_callbacks: &s(&["start", "health"]),
        hostcall_descriptors: &[descriptor_input(&refs, spec.operation)],
        conformance: PluginConformanceInput {
            positive_suite_ref: &r("positive"),
            negative_suite_ref: &r("negative"),
            property_suite_ref: &r("property"),
        },
        policy_refs: &[r("extension-policy")],
        supply_chain_refs: &[r("extension-supply")],
        production_profile: is_production,
    })
    .expect("contract");
    let parsed = parse_plugin_contract(&value).expect("parse contract");
    assert_eq!(parsed.version, spec.version);
    assert_eq!(parsed.production_profile, is_production);
    parsed
}

/// The manifest binding `contract`.
pub(super) fn bound_manifest(contract: &PluginContract) -> PackedValue {
    let refs = core::slice::from_ref(&contract.contract_ref);
    manifest(
        ManifestSpec {
            plugin_id: "plugin:extension",
            artifact_ref: &r("extension-artifact"),
            effect: "effect-extension",
        },
        refs,
    )
}

/// The attenuation of a grant: depth and window vary per test.
#[derive(Clone, Copy)]
pub(super) struct Bounds {
    pub(super) depth: u64,
    pub(super) until: u64,
}

pub(super) const BOUNDS: Bounds = Bounds { depth: 0, until: 16 };
pub(super) const MAX_DEPTH: u64 = 2;

/// A grant for `contract`'s first descriptor, with `operation` and `resource_refs` overridable.
pub(super) fn grant_for(
    manifest: &PluginManifest,
    contract: &PluginContract,
    operation: &str,
    resource_refs: &[String],
    revocation_refs: &[String],
    bounds: Bounds,
) -> PackedValue {
    let descriptor = &contract.hostcall_descriptors[0];
    assert!(!resource_refs.is_empty());
    assert!(!operation.is_empty());
    plugin_capability_grant_value(&PluginCapabilityGrantInput {
        plugin_ref: &manifest.plugin_ref,
        plugin_id: &manifest.plugin_id,
        manifest_ref: &manifest.manifest_ref,
        extension_contract_ref: Some(&contract.contract_ref),
        hostcall_descriptor_ref: &descriptor.descriptor_ref,
        operation,
        input_schema_ref: &descriptor.input_schema_ref,
        output_schema_ref: &descriptor.output_schema_ref,
        resource_refs,
        resource_scope: &resource_refs[0],
        effect_manifest_refs: &descriptor.effect_manifest_refs,
        effect_receipt_refs: &[r("effect-receipt")],
        policy_refs: &manifest.policy_refs,
        issuer_ref: &r("issuer"),
        proof_refs: &[r("proof")],
        attenuation: PluginCapabilityGrantAttenuationInput {
            delegated_scope: &resource_refs[0],
            current_delegation_depth: bounds.depth,
            max_delegation_depth: MAX_DEPTH,
            budget_refs: &[r("budget")],
            valid_from_turn: PLUGIN_INITIAL_TURN,
            valid_until_turn: bounds.until,
        },
        revocation_refs,
        revoked: !revocation_refs.is_empty(),
        replay_class: &descriptor.replay_class,
    })
    .expect("grant")
}

/// The matching grant for `contract`'s first descriptor; revoked when `revocation_refs` is not
/// empty.
pub(super) fn grant(
    manifest: &PluginManifest,
    contract: &PluginContract,
    revocation_refs: &[String],
    until: u64,
) -> PluginCapabilityGrant {
    let descriptor = &contract.hostcall_descriptors[0];
    let bounds = Bounds { until, ..BOUNDS };
    let value =
        grant_for(manifest, contract, &descriptor.operation, &descriptor.resource_refs, revocation_refs, bounds);
    parse_plugin_capability_grant(&value).expect("parse grant")
}

/// One hostcall request; contract hostcalls carry the first contract descriptor's schemas.
pub(super) struct Call<'a> {
    pub(super) operation: &'a str,
    pub(super) hostcall_ref: &'a str,
    pub(super) contracts: &'a [PluginContract],
    pub(super) grants: &'a [PluginCapabilityGrant],
    pub(super) turn: u64,
}

pub(super) fn hostcall(manifest_value: &PackedValue, call: &Call<'_>) -> PackedValue {
    let descriptor = call.contracts.first().map(|contract| &contract.hostcall_descriptors[0]);
    plugin_hostcall_receipt_value(&HostcallReceiptInput {
        manifest_value,
        operation: call.operation,
        hostcall_ref: call.hostcall_ref,
        executor_receipt_ref: &r("executor"),
        effect_receipt_ref: &r("effect-receipt"),
        authority_refs: &[r("authority")],
        capability_grants: call.grants,
        resource_refs: &[r("resource")],
        extension_contracts: call.contracts,
        input_schema_ref: descriptor.map(|descriptor| descriptor.input_schema_ref.as_str()),
        output_schema_ref: descriptor.map(|descriptor| descriptor.output_schema_ref.as_str()),
        evaluation_turn: call.turn,
    })
    .expect("hostcall")
}

/// A primitive hostcall request.
pub(super) fn primitive(manifest_value: &PackedValue, spec: PrimitiveSpec<'_>) -> PackedValue {
    hostcall(manifest_value, &Call {
        operation: spec.operation,
        hostcall_ref: spec.hostcall_ref,
        contracts: &[],
        grants: &[],
        turn: PLUGIN_INITIAL_TURN,
    })
}
