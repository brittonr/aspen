//! Fail-closed contract negotiation: every required contract must be declared, host-supported, and
//! conformant for the profile; optional contracts are omitted only when policy allows it.

use molten_preserves_core::bounded::*;
use molten_preserves_core::build::*;
use molten_preserves_core::model::*;
use molten_preserves_core::schema::*;

use super::terms::*;
use crate::extension::docket::charter::*;
use crate::extension::vocab::*;
use crate::extension::wire::emit::*;
use crate::extension::wire::*;
use crate::failure::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

const DIAGNOSTICS_LABEL: &str = "plugin extension negotiation diagnostics";
const SELECTED_LABEL: &str = "plugin selected extension refs";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PluginNegotiationInput<'a> {
    pub manifest: &'a PluginManifest,
    pub required_contract_refs: &'a [String],
    pub optional_contract_refs: &'a [String],
    pub host_supported_contract_refs: &'a [String],
    pub host_feature_snapshot_ref: &'a str,
    pub extension_contracts: &'a [PluginContract],
    pub production_profile: bool,
    pub allow_optional_omission: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginNegotiationReceipt {
    pub receipt_ref: String,
    pub decision: String,
    pub manifest_ref: String,
    pub required_contract_refs: Vec<String>,
    pub optional_contract_refs: Vec<String>,
    pub selected_contract_refs: Vec<String>,
    pub diagnostics: Vec<String>,
    pub value: PackedValue,
}

/// Whether `reference` is declared, host-supported, and conformant for the profile.
fn is_selectable(input: &PluginNegotiationInput<'_>, reference: &str) -> bool {
    let contract = contract_for_ref(input.extension_contracts, reference);
    let is_listed = |refs: &[String]| refs.iter().any(|listed| listed == reference);
    is_listed(&input.manifest.extension_contract_refs)
        && is_listed(input.host_supported_contract_refs)
        && production_profile_ok(contract, input.production_profile)
}

fn negotiate_required(
    input: &PluginNegotiationInput<'_>,
    selected_refs: &mut impl PushLimited<String>,
    diagnostics: &mut impl PushLimited<String>,
) -> Result<()> {
    let mut sink = DiagnosticSink::new(diagnostics, MAX_PLUGIN_DIAGNOSTICS, DIAGNOSTICS_LABEL);
    for reference in input.required_contract_refs {
        if is_selectable(input, reference) {
            selected_refs.push_limited(reference.clone(), MAX_PLUGIN_REFS, SELECTED_LABEL)?;
        } else {
            sink.push(format!(
                "plugin required extension contract {reference} is missing, incompatible, or lacks production \
                 conformance"
            ))?;
        }
    }
    Ok(())
}

fn negotiate_optional(
    input: &PluginNegotiationInput<'_>,
    selected_refs: &mut impl PushLimited<String>,
    diagnostics: &mut impl PushLimited<String>,
) -> Result<()> {
    let mut sink = DiagnosticSink::new(diagnostics, MAX_PLUGIN_DIAGNOSTICS, DIAGNOSTICS_LABEL);
    for reference in input.optional_contract_refs {
        if is_selectable(input, reference) {
            selected_refs.push_limited(reference.clone(), MAX_PLUGIN_REFS, SELECTED_LABEL)?;
        } else if !input.allow_optional_omission {
            sink.push(format!("plugin optional extension contract {reference} cannot be omitted by policy"))?;
        }
    }
    Ok(())
}

/// The negotiation receipt; it passes only when no required or policy-kept optional contract
/// was refused.
// r[impl molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
pub fn plugin_negotiation_receipt_value(input: &PluginNegotiationInput<'_>) -> Result<PackedValue> {
    rule::references(input.required_contract_refs, "plugin extension required contract refs")?;
    rule::references(input.optional_contract_refs, "plugin extension optional contract refs")?;
    rule::references(input.host_supported_contract_refs, "plugin extension host supported refs")?;
    rule::reference(
        input.host_feature_snapshot_ref,
        molten_preserves_core::view::FieldLabel("plugin extension host feature snapshot ref"),
    )?;
    let mut diagnostics = Vec::new();
    let mut selected_refs = Vec::new();
    negotiate_required(input, &mut selected_refs, &mut diagnostics)?;
    negotiate_optional(input, &mut selected_refs, &mut diagnostics)?;
    let is_required_present = rule::contains_all(&selected_refs, input.required_contract_refs);
    let is_optional_policy_ok =
        input.allow_optional_omission || rule::contains_all(&selected_refs, input.optional_contract_refs);
    let is_conformance_bound = selected_refs.iter().all(|reference| {
        production_profile_ok(contract_for_ref(input.extension_contracts, reference), input.production_profile)
    });
    debug_assert!(!input.manifest.manifest_ref.is_empty());
    debug_assert!(!is_required_present || selected_refs.len() >= input.required_contract_refs.len());
    Ok(record("plugin-extension-negotiation-receipt-v1", vec![
        string(PLUGIN_EXTENSION_NEGOTIATION_RECEIPT_SCHEMA),
        tagged_text(molten_preserves_core::view::FieldLabel("decision"), verdict_of(&diagnostics)),
        tagged_text(molten_preserves_core::view::FieldLabel("manifest"), &input.manifest.manifest_ref),
        tagged("required", refs_sequence(input.required_contract_refs)),
        tagged("optional", refs_sequence(input.optional_contract_refs)),
        tagged("host-supported", refs_sequence(input.host_supported_contract_refs)),
        tagged("selected", refs_sequence(&selected_refs)),
        tagged("diagnostics", texts(&diagnostics)),
        checks_value(&[
            ("required-extensions-present", status(is_required_present)),
            ("optional-omission-policy", status(is_optional_policy_ok)),
            ("conformance-bound", status(is_conformance_bound)),
            ("fail-closed-negotiation", PLUGIN_DECISION_PASS),
            ("no-implicit-fallback", status(diagnostics.is_empty())),
        ]),
    ]))
}

// r[impl molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
pub fn parse_plugin_negotiation_receipt(value: &PackedValue) -> Result<PluginNegotiationReceipt> {
    let context = molten_preserves_core::view::FieldLabel("plugin extension negotiation receipt");
    let label = "plugin-extension-negotiation-receipt-v1";
    let fields = molten_preserves_core::view::simple_record_fields(value, label, PLUGIN_NEGOTIATION_RECEIPT_ARITY)?;
    pick::schema(&fields[0], PLUGIN_EXTENSION_NEGOTIATION_RECEIPT_SCHEMA, context)?;
    let checks = pick::checks(&fields[8])?;
    rule::check_status(
        &checks,
        rule::ExpectedCheck {
            name: "fail-closed-negotiation",
            status: PLUGIN_DECISION_PASS,
        },
        context,
    )?;
    let decision = pick::tagged_decision(&fields[1], "decision")?;
    let diagnostics = pick::tagged_texts(&fields[7], "diagnostics")?;
    rule::coherence(&decision, &checks, &diagnostics, context)?;
    debug_assert!(!decision.is_empty());
    debug_assert!(!checks.is_empty());
    Ok(PluginNegotiationReceipt {
        receipt_ref: canonical_hash(value),
        decision,
        manifest_ref: pick::tagged_ref(&fields[2], "manifest")?,
        required_contract_refs: pick::tagged_refs(&fields[3], "required")?,
        optional_contract_refs: pick::tagged_refs(&fields[4], "optional")?,
        selected_contract_refs: pick::tagged_refs(&fields[6], "selected")?,
        diagnostics,
        value: value.clone(),
    })
}
