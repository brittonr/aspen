//! Contract-by-contract comparisons of an old and a new manifest: retained contracts, versions that
//! do not downgrade, retained hostcall descriptors, unchanged schemas, kept requirements, and
//! production conformance.

use molten_preserves_core::bounded::*;

use super::drift::*;
use super::terms::*;
use crate::extension::vocab::*;
use crate::extension::wire::*;
use crate::failure::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

pub(crate) const DIAGNOSTICS_LABEL: &str = "plugin extension compatibility diagnostics";

/// The new contract with the same extension id as `old_contract`.
fn matching_new_contract<'a>(
    input: &'a PluginCompatibilityInput<'_>,
    old_contract: &PluginContract,
) -> Option<&'a PluginContract> {
    input
        .new_manifest
        .extension_contract_refs
        .iter()
        .filter_map(|reference| contract_for_ref(input.new_contracts, reference))
        .find(|candidate| candidate.extension_id == old_contract.extension_id)
}

/// The old and new contract of every old manifest contract ref; `None` where either is missing.
fn contract_pairs<'a>(
    input: &'a PluginCompatibilityInput<'a>,
) -> impl Iterator<Item = (&'a String, Option<(&'a PluginContract, &'a PluginContract)>)> {
    input.old_manifest.extension_contract_refs.iter().map(move |old_ref| {
        let pair = contract_for_ref(input.old_contracts, old_ref)
            .and_then(|old| matching_new_contract(input, old).map(|new| (old, new)));
        (old_ref, pair)
    })
}

pub(crate) fn retained_required_contracts(
    input: &PluginCompatibilityInput<'_>,
    diagnostics: &mut impl PushLimited<String>,
) -> Result<bool> {
    let mut sink = DiagnosticSink::new(diagnostics, MAX_PLUGIN_DIAGNOSTICS, DIAGNOSTICS_LABEL);
    let mut is_retained = true;
    for old_ref in &input.old_manifest.extension_contract_refs {
        let Some(old_contract) = contract_for_ref(input.old_contracts, old_ref) else {
            is_retained = false;
            sink.push(format!("old plugin extension contract {old_ref} is unavailable for compatibility"))?;
            continue;
        };
        if matching_new_contract(input, old_contract).is_none() {
            is_retained = false;
            let id = &old_contract.extension_id;
            sink.push(format!("plugin extension upgrade removes required extension {id}"))?;
        }
    }
    Ok(is_retained)
}

pub(crate) fn compatible_versions(
    input: &PluginCompatibilityInput<'_>,
    diagnostics: &mut impl PushLimited<String>,
) -> Result<bool> {
    let mut sink = DiagnosticSink::new(diagnostics, MAX_PLUGIN_DIAGNOSTICS, DIAGNOSTICS_LABEL);
    let mut is_compatible = true;
    for (_, pair) in contract_pairs(input) {
        let Some((old, new)) = pair else {
            is_compatible = false;
            continue;
        };
        if !is_not_downgrade(VersionPair {
            new_version: &new.version,
            old_version: &old.version,
        })? {
            is_compatible = false;
            let (id, from, to) = (&old.extension_id, &old.version, &new.version);
            sink.push(format!("plugin extension {id} downgrades from {from} to {to}"))?;
        }
    }
    Ok(is_compatible)
}

pub(crate) fn retained_descriptors(
    input: &PluginCompatibilityInput<'_>,
    diagnostics: &mut impl PushLimited<String>,
) -> Result<bool> {
    debug_assert!(!input.old_manifest.manifest_ref.is_empty());
    debug_assert!(!input.new_manifest.manifest_ref.is_empty());
    let mut sink = DiagnosticSink::new(diagnostics, MAX_PLUGIN_DIAGNOSTICS, DIAGNOSTICS_LABEL);
    let mut is_retained = true;
    for (_, pair) in contract_pairs(input) {
        let Some((old, new)) = pair else {
            is_retained = false;
            continue;
        };
        for descriptor in &old.hostcall_descriptors {
            let is_removed = find_descriptor(new, crate::extension::pact::terms::DescriptorQuery {
                operation: &descriptor.operation,
                descriptor_ref: &descriptor.descriptor_ref,
            })
            .is_none();
            if is_removed && input.migration_refs.is_empty() {
                is_retained = false;
                let operation = &descriptor.operation;
                sink.push(format!("plugin extension upgrade removes required hostcall {operation}"))?;
            }
        }
    }
    Ok(is_retained)
}

/// Whether every retained descriptor keeps its schemas, unless migrations are supplied.
pub(crate) fn schema_compatible(
    input: &PluginCompatibilityInput<'_>,
    diagnostics: &mut impl PushLimited<String>,
) -> Result<bool> {
    let is_same_schema = |old: &PluginHostcallDescriptor, new: &PluginHostcallDescriptor| {
        old.input_schema_ref == new.input_schema_ref && old.output_schema_ref == new.output_schema_ref
    };
    let message = "plugin extension upgrade changes hostcall schema without migration";
    compare_descriptors(input, diagnostics, is_same_schema, message)
}

/// Whether every retained descriptor keeps its authority, resource, and effect requirements,
/// unless migrations are supplied.
pub(crate) fn requirements_compatible(
    input: &PluginCompatibilityInput<'_>,
    diagnostics: &mut impl PushLimited<String>,
) -> Result<bool> {
    let is_kept = |old: &PluginHostcallDescriptor, new: &PluginHostcallDescriptor| {
        rule::contains_all(&new.authority_refs, &old.authority_refs)
            && rule::contains_all(&new.resource_refs, &old.resource_refs)
            && rule::contains_all(&new.effect_manifest_refs, &old.effect_manifest_refs)
    };
    let message = "plugin extension upgrade weakens authority/resource/effect requirements";
    compare_descriptors(input, diagnostics, is_kept, message)
}

fn compare_descriptors(
    input: &PluginCompatibilityInput<'_>,
    diagnostics: &mut impl PushLimited<String>,
    predicate: impl Fn(&PluginHostcallDescriptor, &PluginHostcallDescriptor) -> bool,
    message: &str,
) -> Result<bool> {
    debug_assert!(!message.is_empty());
    debug_assert!(!input.old_manifest.manifest_ref.is_empty());
    let mut sink = DiagnosticSink::new(diagnostics, MAX_PLUGIN_DIAGNOSTICS, DIAGNOSTICS_LABEL);
    let mut is_compatible = true;
    for (_, pair) in contract_pairs(input) {
        let Some((old, new)) = pair else {
            is_compatible = false;
            continue;
        };
        for descriptor in &old.hostcall_descriptors {
            let is_changed = find_descriptor(new, crate::extension::pact::terms::DescriptorQuery {
                operation: &descriptor.operation,
                descriptor_ref: &descriptor.descriptor_ref,
            })
            .is_some_and(|new_descriptor| !predicate(descriptor, new_descriptor));
            if is_changed && input.migration_refs.is_empty() {
                is_compatible = false;
                sink.push(format!("{message}: {}", descriptor.operation))?;
            }
        }
    }
    Ok(is_compatible)
}

pub(crate) fn conformance_bound(
    input: &PluginCompatibilityInput<'_>,
    diagnostics: &mut impl PushLimited<String>,
) -> Result<bool> {
    let mut sink = DiagnosticSink::new(diagnostics, MAX_PLUGIN_DIAGNOSTICS, DIAGNOSTICS_LABEL);
    let mut is_bound = true;
    for new_ref in &input.new_manifest.extension_contract_refs {
        let Some(contract) = contract_for_ref(input.new_contracts, new_ref) else {
            is_bound = false;
            sink.push(format!("new plugin extension contract {new_ref} is unavailable for conformance"))?;
            continue;
        };
        if input.production_profile && !contract.production_profile {
            is_bound = false;
            let id = &contract.extension_id;
            sink.push(format!("plugin extension contract {id} lacks production conformance evidence"))?;
        }
    }
    Ok(is_bound)
}

struct VersionPair<'a> {
    new_version: &'a str,
    old_version: &'a str,
}

fn is_not_downgrade(versions: VersionPair<'_>) -> Result<bool> {
    Ok(semver_parts(versions.new_version)? >= semver_parts(versions.old_version)?)
}

/// The first three dot-separated parts as numbers: each part's leading digits, `0` when it has
/// none, and `0` for a missing part.
fn semver_parts(version: &str) -> Result<[u64; PLUGIN_SEMVER_PARTS]> {
    rule::version(version)?;
    let mut parts = [0_u64; PLUGIN_SEMVER_PARTS];
    for (slot, raw) in parts.iter_mut().zip(version.split('.')) {
        let digits = raw.split(|character: char| !character.is_ascii_digit()).next().unwrap_or_default();
        if !digits.is_empty() {
            *slot = digits.parse::<u64>().map_err(|error| {
                KernelError::invalid_harness(format!(
                    "plugin extension version {version} has unsupported numeric part: {error}"
                ))
            })?;
        }
    }
    Ok(parts)
}
