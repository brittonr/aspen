//! Hostcall receipts: one admitted or denied hostcall, with the evidence its admission saw.

use molten_preserves_core::build::*;
use molten_preserves_core::model::*;
use molten_preserves_core::schema::*;

use super::probe::*;
use super::screen::*;
use crate::extension::docket::charter::*;
use crate::extension::pact::terms::*;
use crate::extension::vocab::*;
use crate::extension::warrant::shape::*;
use crate::extension::wire::emit::*;
use crate::extension::wire::*;
use crate::extension::*;
use crate::failure::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HostcallReceiptInput<'a> {
    pub manifest_value: &'a PackedValue,
    pub operation: &'a str,
    pub hostcall_ref: &'a str,
    pub executor_receipt_ref: &'a str,
    pub effect_receipt_ref: &'a str,
    pub authority_refs: &'a [String],
    pub capability_grants: &'a [PluginCapabilityGrant],
    pub resource_refs: &'a [String],
    pub extension_contracts: &'a [PluginContract],
    pub input_schema_ref: Option<&'a str>,
    pub output_schema_ref: Option<&'a str>,
    pub evaluation_turn: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginHostcallReceipt {
    pub receipt_ref: String,
    pub operation: String,
    pub decision: String,
    pub plugin_ref: String,
    pub manifest_ref: String,
    pub hostcall_ref: String,
    pub capability_grant_refs: Vec<String>,
    pub diagnostics: Vec<String>,
    pub value: PackedValue,
}

fn admission_checks(admission: &Admission) -> PackedValue {
    checks_value(&[
        ("declared-hostcall", status(admission.is_declared_hostcall)),
        ("operation-ref-bound", status(admission.is_operation_ref_bound)),
        ("executor-boundary", PLUGIN_DECISION_PASS),
        ("effect-handle-boundary", PLUGIN_DECISION_PASS),
        ("authority-present", status(admission.has_authority)),
        ("typed-capability-grant-present", status(admission.has_typed_capability_grant)),
        ("capability-grant-match", status(admission.has_matching_capability_grant)),
        ("capability-attenuation-valid", status(admission.is_attenuation_valid)),
        ("capability-revocation-valid", status(admission.is_revocation_valid)),
        ("resource-bound", status(admission.has_resources)),
        ("descriptor-specific-requirements", status(admission.has_descriptor_requirements)),
        ("deny-ambient-side-effect", status(!admission.has_ambient_request || admission.is_declared_hostcall)),
    ])
}

/// The hostcall receipt: it passes only for a declared, ref-bound hostcall with authority and
/// resource evidence, and for an extension hostcall a matching, attenuated, unrevoked grant.
// r[impl molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
pub fn plugin_hostcall_receipt_value(input: &HostcallReceiptInput<'_>) -> Result<PackedValue> {
    let manifest = parse_plugin_manifest(input.manifest_value)?;
    rule::non_empty(input.operation, molten_preserves_core::view::FieldLabel("plugin hostcall operation"))?;
    rule::reference(input.hostcall_ref, molten_preserves_core::view::FieldLabel("plugin hostcall ref"))?;
    rule::reference(
        input.executor_receipt_ref,
        molten_preserves_core::view::FieldLabel("plugin hostcall executor ref"),
    )?;
    rule::reference(input.effect_receipt_ref, molten_preserves_core::view::FieldLabel("plugin hostcall effect ref"))?;
    rule::references(input.authority_refs, "plugin hostcall authority ref")?;
    admit_grants(input.capability_grants)?;
    rule::references(input.resource_refs, "plugin hostcall resource ref")?;
    rule::optional_reference(input.input_schema_ref, "plugin hostcall input schema ref")?;
    rule::optional_reference(input.output_schema_ref, "plugin hostcall output schema ref")?;
    let admission = Admission::of(&manifest, input)?;
    debug_assert!(!manifest.plugin_ref.is_empty());
    debug_assert!(!input.operation.is_empty());
    Ok(record("plugin-hostcall-receipt-v1", vec![
        string(PLUGIN_HOSTCALL_RECEIPT_SCHEMA),
        tagged_text(molten_preserves_core::view::FieldLabel("decision"), verdict_of(&admission.diagnostics)),
        tagged_text(molten_preserves_core::view::FieldLabel("plugin"), &manifest.plugin_ref),
        tagged_text(molten_preserves_core::view::FieldLabel("manifest"), &manifest.manifest_ref),
        tagged_text(molten_preserves_core::view::FieldLabel("operation"), input.operation),
        tagged_text(molten_preserves_core::view::FieldLabel("hostcall"), input.hostcall_ref),
        tagged_text(molten_preserves_core::view::FieldLabel("executor"), input.executor_receipt_ref),
        tagged_text(molten_preserves_core::view::FieldLabel("effect"), input.effect_receipt_ref),
        tagged("authority", refs_sequence(input.authority_refs)),
        tagged("capability-grants", refs_sequence(&admission.capability_grant_refs)),
        tagged("resource", refs_sequence(input.resource_refs)),
        tagged("evaluation-turn", u64_value(input.evaluation_turn)),
        tagged("diagnostics", texts(&admission.diagnostics)),
        admission_checks(&admission),
    ]))
}

/// Reads a hostcall receipt that satisfies its boundary frame and is coherent.
// r[impl molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
pub fn parse_plugin_hostcall_receipt(value: &PackedValue) -> Result<PluginHostcallReceipt> {
    border::check_hostcall_receipt(value)?;
    let context = molten_preserves_core::view::FieldLabel("plugin hostcall receipt");
    let fields = molten_preserves_core::view::simple_record_fields(
        value,
        "plugin-hostcall-receipt-v1",
        PLUGIN_HOSTCALL_RECEIPT_ARITY,
    )?;
    pick::schema(&fields[0], PLUGIN_HOSTCALL_RECEIPT_SCHEMA, context)?;
    let checks = pick::checks(&fields[13])?;
    for expected in ["declared-hostcall", "operation-ref-bound", "capability-grant-match"] {
        rule::check_present(&checks, expected, context)?;
    }
    rule::check_status(
        &checks,
        rule::ExpectedCheck {
            name: "effect-handle-boundary",
            status: PLUGIN_DECISION_PASS,
        },
        context,
    )?;
    let decision = pick::tagged_decision(&fields[1], "decision")?;
    let capability_grant_refs = pick::tagged_refs(&fields[9], "capability-grants")?;
    pick::tagged_whole(&fields[11], "evaluation-turn")?;
    let diagnostics = pick::tagged_texts(&fields[12], "diagnostics")?;
    rule::coherence(&decision, &checks, &diagnostics, context)?;
    debug_assert!(!decision.is_empty());
    debug_assert!(!checks.is_empty());
    Ok(PluginHostcallReceipt {
        receipt_ref: canonical_hash(value),
        decision,
        plugin_ref: pick::tagged_ref(&fields[2], "plugin")?,
        manifest_ref: pick::tagged_ref(&fields[3], "manifest")?,
        operation: pick::tagged_text(&fields[4], "operation")?,
        hostcall_ref: pick::tagged_ref(&fields[5], "hostcall")?,
        capability_grant_refs,
        diagnostics,
        value: value.clone(),
    })
}
