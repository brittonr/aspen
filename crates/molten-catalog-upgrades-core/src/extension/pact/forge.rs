//! The canonical extension contract record.

use molten_preserves_core::bounded::*;
use molten_preserves_core::build::*;
use molten_preserves_core::model::*;
use molten_preserves_core::schema::*;

use super::terms::*;
use crate::extension::vocab::*;
use crate::extension::wire::emit::*;
use crate::extension::wire::*;
use crate::failure::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

const CONTRACT_CHECKS: [(&str, &str); 5] = [
    ("canonical-contract", PLUGIN_DECISION_PASS),
    ("compatible-host-abi", PLUGIN_DECISION_PASS),
    ("descriptor-refs-bound", PLUGIN_DECISION_PASS),
    ("conformance-bound", PLUGIN_DECISION_PASS),
    ("no-ambient-authority", PLUGIN_DECISION_PASS),
];

/// `production` or `development`.
pub(crate) fn profile_name(is_production: bool) -> &'static str {
    if is_production {
        PLUGIN_PROFILE_PRODUCTION
    } else {
        PLUGIN_PROFILE_DEVELOPMENT
    }
}

pub(crate) fn no_descriptors() -> KernelError {
    KernelError::invalid_harness("plugin extension contract requires hostcall descriptors")
}

/// The canonical `plugin-extension-contract-v1` record of an admitted contract.
// r[impl molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
pub fn plugin_contract_value(input: &PluginContractInput<'_>) -> Result<PackedValue> {
    rule::contract_id(input.extension_id)?;
    rule::version(input.version)?;
    rule::abi(input.compatible_host_abi)?;
    rule::lifecycle_callbacks(input.lifecycle_callbacks)?;
    let descriptors = input.hostcall_descriptors;
    let label = "plugin extension hostcall descriptors";
    ensure_count_at_most(descriptors.len(), MAX_PLUGIN_HOSTCALL_DESCRIPTORS, label)?;
    if descriptors.is_empty() {
        return Err(no_descriptors());
    }
    rule::non_empty_references(input.policy_refs, "plugin extension policy refs")?;
    rule::non_empty_references(input.supply_chain_refs, "plugin extension supply-chain refs")?;
    let hostcalls = descriptors.iter().map(descriptor_value).collect::<Result<Vec<_>>>()?;
    debug_assert_eq!(hostcalls.len(), descriptors.len());
    debug_assert!(!hostcalls.is_empty());
    Ok(record("plugin-extension-contract-v1", vec![
        string(PLUGIN_EXTENSION_CONTRACT_SCHEMA),
        tagged_text(molten_preserves_core::view::FieldLabel("extension-id"), input.extension_id),
        tagged_text(molten_preserves_core::view::FieldLabel("version"), input.version),
        tagged_text(molten_preserves_core::view::FieldLabel("host-abi"), input.compatible_host_abi),
        tagged("lifecycle", texts(input.lifecycle_callbacks)),
        tagged("hostcalls", sequence(hostcalls)),
        conformance_value(&input.conformance)?,
        tagged("policy", refs_sequence(input.policy_refs)),
        tagged("supply-chain", refs_sequence(input.supply_chain_refs)),
        tagged_text(molten_preserves_core::view::FieldLabel("profile"), profile_name(input.production_profile)),
        checks_value(&CONTRACT_CHECKS),
    ]))
}

fn descriptor_value(input: &PluginHostcallDescriptorInput<'_>) -> Result<PackedValue> {
    rule::non_empty(input.operation, molten_preserves_core::view::FieldLabel("plugin extension hostcall operation"))?;
    rule::reference(
        input.descriptor_ref,
        molten_preserves_core::view::FieldLabel("plugin extension hostcall descriptor ref"),
    )?;
    rule::reference(
        input.input_schema_ref,
        molten_preserves_core::view::FieldLabel("plugin extension input schema ref"),
    )?;
    rule::reference(
        input.output_schema_ref,
        molten_preserves_core::view::FieldLabel("plugin extension output schema ref"),
    )?;
    rule::non_empty_references(input.authority_refs, "plugin extension authority refs")?;
    rule::non_empty_references(input.resource_refs, "plugin extension resource refs")?;
    rule::non_empty_references(input.effect_manifest_refs, "plugin extension effect manifest refs")?;
    rule::replay_class(input.replay_class)?;
    rule::references(input.error_class_refs, "plugin extension error class refs")?;
    debug_assert!(!input.operation.is_empty());
    debug_assert!(!input.authority_refs.is_empty());
    Ok(record("hostcall-descriptor", vec![
        tagged_text(molten_preserves_core::view::FieldLabel("operation"), input.operation),
        tagged_text(molten_preserves_core::view::FieldLabel("descriptor"), input.descriptor_ref),
        tagged_text(molten_preserves_core::view::FieldLabel("input-schema"), input.input_schema_ref),
        tagged_text(molten_preserves_core::view::FieldLabel("output-schema"), input.output_schema_ref),
        tagged("authority", refs_sequence(input.authority_refs)),
        tagged("resource", refs_sequence(input.resource_refs)),
        tagged("effects", refs_sequence(input.effect_manifest_refs)),
        tagged_text(molten_preserves_core::view::FieldLabel("replay"), input.replay_class),
        tagged("errors", refs_sequence(input.error_class_refs)),
    ]))
}

fn conformance_value(input: &PluginConformanceInput<'_>) -> Result<PackedValue> {
    rule::reference(
        input.positive_suite_ref,
        molten_preserves_core::view::FieldLabel("plugin extension positive conformance ref"),
    )?;
    rule::reference(
        input.negative_suite_ref,
        molten_preserves_core::view::FieldLabel("plugin extension negative conformance ref"),
    )?;
    rule::reference(
        input.property_suite_ref,
        molten_preserves_core::view::FieldLabel("plugin extension property conformance ref"),
    )?;
    Ok(record("conformance", vec![
        tagged_text(molten_preserves_core::view::FieldLabel("positive"), input.positive_suite_ref),
        tagged_text(molten_preserves_core::view::FieldLabel("negative"), input.negative_suite_ref),
        tagged_text(molten_preserves_core::view::FieldLabel("property"), input.property_suite_ref),
    ]))
}
