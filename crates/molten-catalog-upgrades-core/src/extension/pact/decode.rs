//! Extension contract parsing: the boundary frame first, then the contract rules.

use molten_preserves_core::bounded::*;
use molten_preserves_core::build::*;
use molten_preserves_core::model::*;
use molten_preserves_core::schema::*;

use super::forge::*;
use super::terms::*;
use crate::extension::vocab::*;
use crate::extension::wire::*;
use crate::extension::*;
use crate::failure::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

const DESCRIPTORS_LABEL: &str = "plugin extension hostcall descriptors";

/// Reads and admits a `plugin-extension-contract-v1` record that satisfies its boundary frame.
// r[impl molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
pub fn parse_plugin_contract(value: &PackedValue) -> Result<PluginContract> {
    border::check_contract(value)?;
    let context = molten_preserves_core::view::FieldLabel("plugin extension contract");
    let fields = molten_preserves_core::view::simple_record_fields(
        value,
        "plugin-extension-contract-v1",
        PLUGIN_CONTRACT_ARITY,
    )?;
    pick::schema(&fields[0], PLUGIN_EXTENSION_CONTRACT_SCHEMA, context)?;
    let contract = read_fields(value, fields)?;
    let checks = pick::checks(&fields[10])?;
    rule::check_status(
        &checks,
        rule::ExpectedCheck {
            name: "canonical-contract",
            status: PLUGIN_DECISION_PASS,
        },
        context,
    )?;
    rule::check_status(
        &checks,
        rule::ExpectedCheck {
            name: "no-ambient-authority",
            status: PLUGIN_DECISION_PASS,
        },
        context,
    )?;
    rule::contract_id(&contract.extension_id)?;
    rule::version(&contract.version)?;
    rule::abi(&contract.compatible_host_abi)?;
    rule::lifecycle_callbacks(&contract.lifecycle_callbacks)?;
    if contract.hostcall_descriptors.is_empty() {
        return Err(no_descriptors());
    }
    rule::non_empty_references(&contract.policy_refs, "plugin extension policy refs")?;
    rule::non_empty_references(&contract.supply_chain_refs, "plugin extension supply-chain refs")?;
    debug_assert!(!contract.hostcall_descriptors.is_empty());
    debug_assert!(!contract.extension_id.is_empty());
    Ok(contract)
}

/// The contract fields in record order, with the record's identity and value.
fn read_fields(value: &PackedValue, fields: &[PackedValue]) -> Result<PluginContract> {
    Ok(PluginContract {
        contract_ref: canonical_hash(value),
        extension_id: pick::tagged_text(&fields[1], "extension-id")?,
        version: pick::tagged_text(&fields[2], "version")?,
        compatible_host_abi: pick::tagged_text(&fields[3], "host-abi")?,
        lifecycle_callbacks: pick::tagged_texts(&fields[4], "lifecycle")?,
        hostcall_descriptors: descriptors(&fields[5])?,
        conformance: conformance(&fields[6])?,
        policy_refs: pick::tagged_refs(&fields[7], "policy")?,
        supply_chain_refs: pick::tagged_refs(&fields[8], "supply-chain")?,
        production_profile: profile(&fields[9])?,
        value: value.clone(),
    })
}

fn descriptors(value: &PackedValue) -> Result<Vec<PluginHostcallDescriptor>> {
    let [items] = molten_preserves_core::view::simple_record_fields(value, "hostcalls", 1)? else {
        return Err(KernelError::invalid_harness("expected <hostcalls ...> with arity 1"));
    };
    let entries = pick::items(items, "plugin extension hostcalls")?;
    ensure_count_at_most(entries.len(), MAX_PLUGIN_HOSTCALL_DESCRIPTORS, DESCRIPTORS_LABEL)?;
    let mut parsed = Vec::with_capacity(entries.len());
    for entry in entries {
        parsed.push_limited(descriptor(entry)?, MAX_PLUGIN_HOSTCALL_DESCRIPTORS, DESCRIPTORS_LABEL)?;
    }
    ensure_unique(&parsed)?;
    Ok(parsed)
}

fn descriptor(value: &PackedValue) -> Result<PluginHostcallDescriptor> {
    let fields = molten_preserves_core::view::simple_record_fields(
        value,
        "hostcall-descriptor",
        PLUGIN_HOSTCALL_DESCRIPTOR_ARITY,
    )?;
    let descriptor = PluginHostcallDescriptor {
        operation: pick::tagged_text(&fields[0], "operation")?,
        descriptor_ref: pick::tagged_ref(&fields[1], "descriptor")?,
        input_schema_ref: pick::tagged_ref(&fields[2], "input-schema")?,
        output_schema_ref: pick::tagged_ref(&fields[3], "output-schema")?,
        authority_refs: pick::tagged_refs(&fields[4], "authority")?,
        resource_refs: pick::tagged_refs(&fields[5], "resource")?,
        effect_manifest_refs: pick::tagged_refs(&fields[6], "effects")?,
        replay_class: pick::tagged_text(&fields[7], "replay")?,
        error_class_refs: pick::tagged_refs(&fields[8], "errors")?,
    };
    rule::non_empty(
        &descriptor.operation,
        molten_preserves_core::view::FieldLabel("plugin extension hostcall operation"),
    )?;
    rule::non_empty_references(&descriptor.authority_refs, "plugin extension authority refs")?;
    rule::non_empty_references(&descriptor.resource_refs, "plugin extension resource refs")?;
    rule::non_empty_references(&descriptor.effect_manifest_refs, "plugin extension effect manifest refs")?;
    rule::replay_class(&descriptor.replay_class)?;
    debug_assert!(!descriptor.operation.is_empty());
    debug_assert!(!descriptor.authority_refs.is_empty());
    Ok(descriptor)
}

fn ensure_unique(descriptors: &[PluginHostcallDescriptor]) -> Result<()> {
    let mut seen = alloc::collections::BTreeSet::new();
    for descriptor in descriptors {
        if !seen.insert((descriptor.operation.as_str(), descriptor.descriptor_ref.as_str())) {
            let message = format!("duplicate plugin extension hostcall descriptor {}", descriptor.operation);
            return Err(KernelError::invalid_harness(message));
        }
    }
    Ok(())
}

fn conformance(value: &PackedValue) -> Result<PluginConformance> {
    let [positive, negative, property] = molten_preserves_core::view::simple_record_fields(value, "conformance", 3)?
    else {
        return Err(KernelError::invalid_harness("expected <conformance ...> with arity 3"));
    };
    Ok(PluginConformance {
        positive_suite_ref: pick::tagged_ref(positive, "positive")?,
        negative_suite_ref: pick::tagged_ref(negative, "negative")?,
        property_suite_ref: pick::tagged_ref(property, "property")?,
    })
}

fn profile(value: &PackedValue) -> Result<bool> {
    let profile = pick::tagged_text(value, "profile")?;
    match profile.as_str() {
        PLUGIN_PROFILE_PRODUCTION => Ok(true),
        PLUGIN_PROFILE_DEVELOPMENT => Ok(false),
        _ => Err(KernelError::invalid_harness(format!(
            "plugin extension profile {profile} must be production or development"
        ))),
    }
}
