//! The canonical capability grant record and the admission rules its builder and parser share.

use molten_preserves_core::build::*;
use molten_preserves_core::model::*;
use molten_preserves_core::schema::*;

use super::shape::*;
use crate::extension::vocab::*;
use crate::extension::wire::emit::*;
use crate::extension::wire::*;
use crate::failure::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

const GRANT_CHECKS: [(&str, &str); 8] = [
    ("canonical-capability-grant", PLUGIN_DECISION_PASS),
    ("typed-capability-ref", PLUGIN_DECISION_PASS),
    ("subject-bound", PLUGIN_DECISION_PASS),
    ("descriptor-bound", PLUGIN_DECISION_PASS),
    ("policy-proof-bound", PLUGIN_DECISION_PASS),
    ("attenuation-deterministic", PLUGIN_DECISION_PASS),
    ("revocation-explicit", PLUGIN_DECISION_PASS),
    ("no-ambient-authority", PLUGIN_DECISION_PASS),
];

/// The subject, descriptor, resource, effect, policy, proof, attenuation, revocation, and replay
/// rules every grant meets, in the order the shell checked them.
pub(crate) fn admit(input: &PluginCapabilityGrantInput<'_>) -> Result<()> {
    rule::reference(
        input.plugin_ref,
        molten_preserves_core::view::FieldLabel("plugin capability grant subject plugin ref"),
    )?;
    rule::plugin_id(input.plugin_id)?;
    rule::reference(
        input.manifest_ref,
        molten_preserves_core::view::FieldLabel("plugin capability grant manifest ref"),
    )?;
    rule::optional_reference(input.extension_contract_ref, "plugin capability grant extension contract ref")?;
    rule::reference(
        input.hostcall_descriptor_ref,
        molten_preserves_core::view::FieldLabel("plugin capability grant hostcall descriptor ref"),
    )?;
    rule::non_empty(input.operation, molten_preserves_core::view::FieldLabel("plugin capability grant operation"))?;
    rule::reference(
        input.input_schema_ref,
        molten_preserves_core::view::FieldLabel("plugin capability grant input schema ref"),
    )?;
    rule::reference(
        input.output_schema_ref,
        molten_preserves_core::view::FieldLabel("plugin capability grant output schema ref"),
    )?;
    rule::non_empty_references(input.resource_refs, "plugin capability grant resource refs")?;
    rule::non_empty(
        input.resource_scope,
        molten_preserves_core::view::FieldLabel("plugin capability grant resource scope"),
    )?;
    rule::non_empty_references(input.effect_manifest_refs, "plugin capability grant effect manifest refs")?;
    rule::non_empty_references(input.effect_receipt_refs, "plugin capability grant effect receipt refs")?;
    rule::non_empty_references(input.policy_refs, "plugin capability grant policy refs")?;
    debug_assert!(!input.operation.is_empty());
    debug_assert!(!input.resource_refs.is_empty());
    admit_tail(input)
}

/// The issuer, proof, attenuation, revocation, and replay rules. A parsed grant's issuer was
/// already read as a content ref, so re-checking it cannot change the parser's outcome.
fn admit_tail(input: &PluginCapabilityGrantInput<'_>) -> Result<()> {
    rule::reference(input.issuer_ref, molten_preserves_core::view::FieldLabel("plugin capability grant issuer ref"))?;
    rule::non_empty_references(input.proof_refs, "plugin capability grant proof refs")?;
    admit_attenuation(&input.attenuation)?;
    rule::references(input.revocation_refs, "plugin capability grant revocation refs")?;
    rule::replay_class(input.replay_class)
}

fn admit_attenuation(input: &PluginCapabilityGrantAttenuationInput<'_>) -> Result<()> {
    rule::non_empty(
        input.delegated_scope,
        molten_preserves_core::view::FieldLabel("plugin capability grant delegated scope"),
    )?;
    rule::non_empty_references(input.budget_refs, "plugin capability grant budget refs")?;
    if input.valid_from_turn > input.valid_until_turn {
        return Err(KernelError::invalid_harness("plugin capability grant validity window is inverted"));
    }
    Ok(())
}

fn attenuation_value(input: &PluginCapabilityGrantAttenuationInput<'_>) -> PackedValue {
    record("attenuation", vec![
        tagged_text(molten_preserves_core::view::FieldLabel("scope"), input.delegated_scope),
        tagged("delegation-depth", u64_value(input.current_delegation_depth)),
        tagged("max-delegation-depth", u64_value(input.max_delegation_depth)),
        tagged("budgets", refs_sequence(input.budget_refs)),
        record("validity", vec![
            tagged("from", u64_value(input.valid_from_turn)),
            tagged("until", u64_value(input.valid_until_turn)),
        ]),
    ])
}

/// The canonical `plugin-capability-grant-v1` record of an admitted grant.
// r[impl molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
pub fn plugin_capability_grant_value(input: &PluginCapabilityGrantInput<'_>) -> Result<PackedValue> {
    admit(input)?;
    debug_assert!(!input.plugin_id.is_empty());
    debug_assert!(input.attenuation.valid_from_turn <= input.attenuation.valid_until_turn);
    Ok(record("plugin-capability-grant-v1", vec![
        string(PLUGIN_CAPABILITY_GRANT_SCHEMA),
        record("subject", vec![
            tagged_text(molten_preserves_core::view::FieldLabel("plugin"), input.plugin_ref),
            tagged_text(molten_preserves_core::view::FieldLabel("plugin-id"), input.plugin_id),
            tagged_text(molten_preserves_core::view::FieldLabel("manifest"), input.manifest_ref),
        ]),
        tagged("extension-contract", optional_ref_value(input.extension_contract_ref)),
        record("hostcall", vec![
            tagged_text(molten_preserves_core::view::FieldLabel("descriptor"), input.hostcall_descriptor_ref),
            tagged_text(molten_preserves_core::view::FieldLabel("operation"), input.operation),
            tagged_text(molten_preserves_core::view::FieldLabel("input-schema"), input.input_schema_ref),
            tagged_text(molten_preserves_core::view::FieldLabel("output-schema"), input.output_schema_ref),
        ]),
        record("resource", vec![refs_sequence(input.resource_refs), string(input.resource_scope)]),
        record("effects", vec![
            refs_sequence(input.effect_manifest_refs),
            refs_sequence(input.effect_receipt_refs),
        ]),
        tagged("policy", refs_sequence(input.policy_refs)),
        tagged_text(molten_preserves_core::view::FieldLabel("issuer"), input.issuer_ref),
        tagged("proofs", refs_sequence(input.proof_refs)),
        attenuation_value(&input.attenuation),
        record("revocation", vec![
            refs_sequence(input.revocation_refs),
            bool_value(BooleanAtom::from(input.revoked)),
        ]),
        tagged_text(molten_preserves_core::view::FieldLabel("replay"), input.replay_class),
        checks_value(&GRANT_CHECKS),
    ]))
}
