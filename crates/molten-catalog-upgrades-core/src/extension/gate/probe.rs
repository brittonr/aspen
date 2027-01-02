//! Capability grant matching for an extension hostcall: the grant must name this plugin, manifest,
//! contract, descriptor, and operation, carry the descriptor's schemas, resources, effects, and the
//! manifest's policy with proofs, sit inside its attenuation window and scope, and not be revoked.

use molten_preserves_core::bounded::*;

use super::ticket::*;
use crate::extension::docket::charter::*;
use crate::extension::pact::terms::*;
use crate::extension::vocab::*;
use crate::extension::warrant::shape::*;
use crate::extension::wire::*;
use crate::failure::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

pub(crate) const DIAGNOSTICS_LABEL: &str = "plugin hostcall diagnostics";

/// A manifest-bound contract's descriptor for the requested operation and ref.
#[derive(Debug, Clone, Copy)]
pub(crate) struct BoundDescriptor<'a> {
    pub(crate) contract_ref: &'a str,
    pub(crate) descriptor: &'a PluginHostcallDescriptor,
}

/// The first fully matching grant, and whether every identity-matching grant had a valid
/// attenuation and was unrevoked.
#[derive(Debug, Clone, Copy)]
pub(crate) struct GrantMatch<'a> {
    pub(crate) grant: Option<&'a PluginCapabilityGrant>,
    pub(crate) is_attenuation_valid: bool,
    pub(crate) is_revocation_valid: bool,
}

impl GrantMatch<'_> {
    /// The outcome for a primitive hostcall, which needs no grant.
    pub(crate) fn unneeded() -> Self {
        Self {
            grant: None,
            is_attenuation_valid: true,
            is_revocation_valid: true,
        }
    }
}

pub(crate) fn matching_grant<'a>(
    manifest: &PluginManifest,
    bound: &BoundDescriptor<'_>,
    input: &HostcallReceiptInput<'a>,
) -> GrantMatch<'a> {
    debug_assert!(!manifest.plugin_ref.is_empty());
    debug_assert!(!bound.contract_ref.is_empty());
    let mut is_any_attenuation_invalid = false;
    let mut is_any_revocation_invalid = false;
    for grant in input.capability_grants.iter().filter(|grant| identity_matches(manifest, bound, grant)) {
        let is_attenuation_valid = attenuation_matches(grant, input.evaluation_turn, input.resource_refs);
        let is_revocation_valid = !grant.revoked;
        let is_usable = is_attenuation_valid && is_revocation_valid;
        if is_usable && context_matches(manifest, bound.descriptor, input, grant) {
            return GrantMatch {
                grant: Some(grant),
                is_attenuation_valid,
                is_revocation_valid,
            };
        }
        is_any_attenuation_invalid |= !is_attenuation_valid;
        is_any_revocation_invalid |= !is_revocation_valid;
    }
    GrantMatch {
        grant: None,
        is_attenuation_valid: !is_any_attenuation_invalid,
        is_revocation_valid: !is_any_revocation_invalid,
    }
}

fn subject_matches(manifest: &PluginManifest, grant: &PluginCapabilityGrant) -> bool {
    grant.plugin_ref == manifest.plugin_ref
        && grant.plugin_id == manifest.plugin_id
        && grant.manifest_ref == manifest.manifest_ref
}

fn identity_matches(manifest: &PluginManifest, bound: &BoundDescriptor<'_>, grant: &PluginCapabilityGrant) -> bool {
    subject_matches(manifest, grant)
        && grant.extension_contract_ref.as_deref() == Some(bound.contract_ref)
        && grant.hostcall_descriptor_ref == bound.descriptor.descriptor_ref
        && grant.operation == bound.descriptor.operation
}

fn schemas_match(
    descriptor: &PluginHostcallDescriptor,
    input: &HostcallReceiptInput<'_>,
    grant: &PluginCapabilityGrant,
) -> bool {
    grant.input_schema_ref == descriptor.input_schema_ref
        && grant.output_schema_ref == descriptor.output_schema_ref
        && input.input_schema_ref == Some(grant.input_schema_ref.as_str())
        && input.output_schema_ref == Some(grant.output_schema_ref.as_str())
}

fn context_matches(
    manifest: &PluginManifest,
    descriptor: &PluginHostcallDescriptor,
    input: &HostcallReceiptInput<'_>,
    grant: &PluginCapabilityGrant,
) -> bool {
    schemas_match(descriptor, input, grant)
        && rule::contains_all(&grant.resource_refs, &descriptor.resource_refs)
        && rule::contains_all(&grant.resource_refs, input.resource_refs)
        && rule::contains_all(&grant.effect_manifest_refs, &descriptor.effect_manifest_refs)
        && grant.effect_receipt_refs.iter().any(|reference| reference == input.effect_receipt_ref)
        && rule::contains_all(&grant.policy_refs, &manifest.policy_refs)
        && !grant.proof_refs.is_empty()
}

fn is_within_window(grant: &PluginCapabilityGrant, evaluation_turn: u64) -> bool {
    let attenuation = &grant.attenuation;
    attenuation.valid_from_turn <= evaluation_turn && evaluation_turn <= attenuation.valid_until_turn
}

fn attenuation_matches(grant: &PluginCapabilityGrant, evaluation_turn: u64, resource_refs: &[String]) -> bool {
    grant.attenuation.current_delegation_depth <= grant.attenuation.max_delegation_depth
        && is_within_window(grant, evaluation_turn)
        && resource_scope_matches(&grant.resource_scope, resource_refs)
        && resource_scope_matches(&grant.attenuation.delegated_scope, resource_refs)
}

fn resource_scope_matches(scope: &str, resource_refs: &[String]) -> bool {
    scope == "*" || resource_refs.iter().any(|reference| reference == scope)
}

/// The first identity mismatch of `grant`, if any.
fn identity_mismatch(
    manifest: &PluginManifest,
    bound: &BoundDescriptor<'_>,
    grant: &PluginCapabilityGrant,
) -> Option<&'static str> {
    if !subject_matches(manifest, grant) {
        return Some("wrong-manifest");
    }
    if grant.extension_contract_ref.as_deref() != Some(bound.contract_ref) {
        return Some("wrong-extension");
    }
    if grant.operation != bound.descriptor.operation {
        return Some("wrong-operation");
    }
    (grant.hostcall_descriptor_ref != bound.descriptor.descriptor_ref).then_some("wrong-descriptor")
}

/// Every context mismatch of an identity-matching `grant`, in diagnostic order.
fn context_mismatches(
    bound: &BoundDescriptor<'_>,
    input: &HostcallReceiptInput<'_>,
    grant: &PluginCapabilityGrant,
) -> [(bool, &'static str); 5] {
    let attenuation = &grant.attenuation;
    let is_resource_mismatch = !rule::contains_all(&grant.resource_refs, &bound.descriptor.resource_refs)
        || !rule::contains_all(&grant.resource_refs, input.resource_refs)
        || !resource_scope_matches(&grant.resource_scope, input.resource_refs);
    [
        (!schemas_match(bound.descriptor, input, grant), "wrong-schema"),
        (is_resource_mismatch, "wrong-resource"),
        (attenuation.current_delegation_depth > attenuation.max_delegation_depth, "over-delegated"),
        (!is_within_window(grant, input.evaluation_turn), "expired"),
        (grant.revoked, "revoked"),
    ]
}

/// One diagnostic per mismatch of every supplied grant: the first identity mismatch, or else
/// every context mismatch.
pub(crate) fn collect_mismatch_diagnostics(
    manifest: &PluginManifest,
    bound: &BoundDescriptor<'_>,
    input: &HostcallReceiptInput<'_>,
    diagnostics: &mut impl PushLimited<String>,
) -> Result<()> {
    let mut sink = DiagnosticSink::new(diagnostics, MAX_PLUGIN_DIAGNOSTICS, DIAGNOSTICS_LABEL);
    let operation = input.operation;
    for grant in input.capability_grants {
        if let Some(mismatch) = identity_mismatch(manifest, bound, grant) {
            sink.push(format!("plugin hostcall {operation} {mismatch} capability grant"))?;
            continue;
        }
        for (_, mismatch) in context_mismatches(bound, input, grant).into_iter().filter(|(is_mismatch, _)| *is_mismatch)
        {
            sink.push(format!("plugin hostcall {operation} {mismatch} capability grant"))?;
        }
    }
    Ok(())
}

pub(crate) fn grant_refs(grants: &[PluginCapabilityGrant]) -> Vec<String> {
    grants.iter().map(|grant| grant.typed_ref.as_str().to_owned()).collect()
}

pub(crate) fn admit_grants(grants: &[PluginCapabilityGrant]) -> Result<()> {
    ensure_count_at_most(grants.len(), MAX_PLUGIN_REFS, "plugin capability grant refs")?;
    grants.iter().try_for_each(|grant| {
        rule::reference(
            grant.typed_ref.as_str(),
            molten_preserves_core::view::FieldLabel("plugin capability grant ref"),
        )
    })
}
