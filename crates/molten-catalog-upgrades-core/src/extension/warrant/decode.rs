//! Capability grant parsing and reference classification.

use molten_preserves_core::build::*;
use molten_preserves_core::model::*;
use molten_preserves_core::schema::*;

use super::encode::*;
use super::shape::*;
use crate::extension::vocab::*;
use crate::extension::wire::*;
use crate::failure::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// The fields of `<label ...>` with exactly `N` fields.
fn exact<'a, const N: usize>(value: &'a PackedValue, label: &str) -> Result<&'a [PackedValue; N]> {
    let arity = u64::try_from(N).map_err(|_| KernelError::invalid_harness("record arity overflow"))?;
    let fields = molten_preserves_core::view::simple_record_fields(value, label, arity)?;
    fields
        .try_into()
        .map_err(|_| KernelError::invalid_harness(format!("expected <{label} ...> with arity {N}")))
}

/// Whether `value` parses as a capability grant.
pub fn classify_plugin_reference_value(value: &PackedValue) -> PluginReferenceRole {
    if parse_plugin_capability_grant(value).is_ok() {
        PluginReferenceRole::CapabilityGrant
    } else {
        PluginReferenceRole::OtherArtifact
    }
}

/// Reads and admits a `plugin-capability-grant-v1` record; its identity is its typed ref.
// r[impl molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
pub fn parse_plugin_capability_grant(value: &PackedValue) -> Result<PluginCapabilityGrant> {
    let fields = molten_preserves_core::view::simple_record_fields(
        value,
        "plugin-capability-grant-v1",
        PLUGIN_CAPABILITY_GRANT_ARITY,
    )?;
    let context = molten_preserves_core::view::FieldLabel("plugin capability grant");
    pick::schema(&fields[0], PLUGIN_CAPABILITY_GRANT_SCHEMA, context)?;
    let grant = read_fields(value, fields)?;
    let checks = pick::checks(&fields[12])?;
    for expected in [
        "canonical-capability-grant",
        "typed-capability-ref",
        "no-ambient-authority",
    ] {
        rule::check_status(
            &checks,
            rule::ExpectedCheck {
                name: expected,
                status: PLUGIN_DECISION_PASS,
            },
            context,
        )?;
    }
    admit(&input_of(&grant))?;
    debug_assert!(!grant.grant_ref.is_empty());
    debug_assert!(!checks.is_empty());
    Ok(grant)
}

fn read_fields(value: &PackedValue, fields: &[PackedValue]) -> Result<PluginCapabilityGrant> {
    let [plugin_ref, plugin_id, manifest_ref] = subject(&fields[1])?;
    let extension_contract_ref = pick::tagged_optional_ref(&fields[2], "extension-contract")?;
    let [hostcall_descriptor_ref, operation, input_schema_ref, output_schema_ref] = hostcall(&fields[3])?;
    let (resource_refs, resource_scope) = resource(&fields[4])?;
    let (effect_manifest_refs, effect_receipt_refs) = effects(&fields[5])?;
    let policy_refs = pick::tagged_refs(&fields[6], "policy")?;
    let issuer_ref = pick::tagged_ref(&fields[7], "issuer")?;
    let proof_refs = pick::tagged_refs(&fields[8], "proofs")?;
    let attenuation = attenuation(&fields[9])?;
    let (revocation_refs, revoked) = revocation(&fields[10])?;
    let replay_class = pick::tagged_text(&fields[11], "replay")?;
    let grant_ref = canonical_hash(value);
    debug_assert!(!grant_ref.is_empty());
    debug_assert!(!operation.is_empty());
    Ok(PluginCapabilityGrant {
        typed_ref: CapabilityGrantRef::new(grant_ref.clone()),
        grant_ref,
        plugin_ref,
        plugin_id,
        manifest_ref,
        extension_contract_ref,
        hostcall_descriptor_ref,
        operation,
        input_schema_ref,
        output_schema_ref,
        resource_refs,
        resource_scope,
        effect_manifest_refs,
        effect_receipt_refs,
        policy_refs,
        issuer_ref,
        proof_refs,
        attenuation,
        revocation_refs,
        revoked,
        replay_class,
        value: value.clone(),
    })
}

fn input_of(grant: &PluginCapabilityGrant) -> PluginCapabilityGrantInput<'_> {
    PluginCapabilityGrantInput {
        plugin_ref: &grant.plugin_ref,
        plugin_id: &grant.plugin_id,
        manifest_ref: &grant.manifest_ref,
        extension_contract_ref: grant.extension_contract_ref.as_deref(),
        hostcall_descriptor_ref: &grant.hostcall_descriptor_ref,
        operation: &grant.operation,
        input_schema_ref: &grant.input_schema_ref,
        output_schema_ref: &grant.output_schema_ref,
        resource_refs: &grant.resource_refs,
        resource_scope: &grant.resource_scope,
        effect_manifest_refs: &grant.effect_manifest_refs,
        effect_receipt_refs: &grant.effect_receipt_refs,
        policy_refs: &grant.policy_refs,
        issuer_ref: &grant.issuer_ref,
        proof_refs: &grant.proof_refs,
        attenuation: PluginCapabilityGrantAttenuationInput {
            delegated_scope: &grant.attenuation.delegated_scope,
            current_delegation_depth: grant.attenuation.current_delegation_depth,
            max_delegation_depth: grant.attenuation.max_delegation_depth,
            budget_refs: &grant.attenuation.budget_refs,
            valid_from_turn: grant.attenuation.valid_from_turn,
            valid_until_turn: grant.attenuation.valid_until_turn,
        },
        revocation_refs: &grant.revocation_refs,
        revoked: grant.revoked,
        replay_class: &grant.replay_class,
    }
}

fn subject(value: &PackedValue) -> Result<[String; 3]> {
    let [plugin, plugin_id, manifest] = exact(value, "subject")?;
    Ok([
        pick::tagged_ref(plugin, "plugin")?,
        pick::tagged_text(plugin_id, "plugin-id")?,
        pick::tagged_ref(manifest, "manifest")?,
    ])
}

fn hostcall(value: &PackedValue) -> Result<[String; 4]> {
    let [descriptor, operation, input, output] = exact(value, "hostcall")?;
    Ok([
        pick::tagged_ref(descriptor, "descriptor")?,
        pick::tagged_text(operation, "operation")?,
        pick::tagged_ref(input, "input-schema")?,
        pick::tagged_ref(output, "output-schema")?,
    ])
}

fn resource(value: &PackedValue) -> Result<(Vec<String>, String)> {
    let [refs, scope] = exact(value, "resource")?;
    let resource_refs = pick::refs(refs, "plugin capability grant resource refs")?;
    let scope = pick::text(scope, "plugin capability grant resource scope")?;
    Ok((resource_refs, scope))
}

fn effects(value: &PackedValue) -> Result<(Vec<String>, Vec<String>)> {
    let [manifests, receipts] = exact(value, "effects")?;
    Ok((
        pick::refs(manifests, "plugin capability grant effect manifest refs")?,
        pick::refs(receipts, "plugin capability grant effect receipt refs")?,
    ))
}

fn revocation(value: &PackedValue) -> Result<(Vec<String>, bool)> {
    let [refs, flag] = exact(value, "revocation")?;
    let refs = pick::refs(refs, "plugin capability grant revocation refs")?;
    let PackedValue::Boolean(is_revoked) = flag else {
        return Err(KernelError::invalid_harness("plugin capability grant revoked flag must be boolean"));
    };
    Ok((refs, *is_revoked))
}

fn attenuation(value: &PackedValue) -> Result<PluginCapabilityGrantAttenuation> {
    let [scope, depth, max_depth, budgets, validity] = exact(value, "attenuation")?;
    let [from, until] = exact(validity, "validity")?;
    Ok(PluginCapabilityGrantAttenuation {
        delegated_scope: pick::tagged_text(scope, "scope")?,
        current_delegation_depth: pick::tagged_whole(depth, "delegation-depth")?,
        max_delegation_depth: pick::tagged_whole(max_depth, "max-delegation-depth")?,
        budget_refs: pick::tagged_refs(budgets, "budgets")?,
        valid_from_turn: pick::tagged_whole(from, "from")?,
        valid_until_turn: pick::tagged_whole(until, "until")?,
    })
}
