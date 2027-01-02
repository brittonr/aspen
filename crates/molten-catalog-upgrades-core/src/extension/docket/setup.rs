//! Install and permission receipts: install records the manifest without granting authority, and
//! permission review binds current policy, resource, supply-chain, authority, and effect evidence.

use molten_preserves_core::bounded::*;
use molten_preserves_core::build::*;
use molten_preserves_core::model::*;
use molten_preserves_core::schema::*;

use super::charter::*;
use crate::extension::vocab::*;
use crate::extension::wire::emit::*;
use crate::extension::wire::*;
use crate::failure::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// The install evidence the shell observed: the manifest and whether its artifact is in the
/// registry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PluginInstallInput<'a> {
    pub manifest: &'a PluginManifest,
    pub has_artifact: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginInstallReceipt {
    pub receipt_ref: String,
    pub decision: String,
    pub plugin_ref: String,
    pub manifest_ref: String,
    pub artifact_ref: String,
    pub diagnostics: Vec<String>,
    pub value: PackedValue,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PermissionReviewInput<'a> {
    pub manifest_value: &'a PackedValue,
    pub authority_refs: &'a [String],
    pub policy_refs: &'a [String],
    pub resource_refs: &'a [String],
    pub effect_receipt_refs: &'a [String],
    pub supply_chain_refs: &'a [String],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginPermissionReceipt {
    pub receipt_ref: String,
    pub decision: String,
    pub plugin_ref: String,
    pub manifest_ref: String,
    pub diagnostics: Vec<String>,
    pub value: PackedValue,
}

/// The install receipt: it passes only when the manifest's artifact is present, and never loads
/// code or grants activation.
// r[impl molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
pub fn plugin_install_receipt_value(input: &PluginInstallInput<'_>) -> Result<PackedValue> {
    let manifest = input.manifest;
    let mut diagnostics = Vec::new();
    if !input.has_artifact {
        let diagnostic = format!("plugin artifact {} is not present in registry", manifest.artifact_ref);
        diagnostics.push_limited(diagnostic, MAX_PLUGIN_DIAGNOSTICS, "plugin install diagnostics")?;
    }
    let decision = if input.has_artifact {
        PLUGIN_DECISION_PASS
    } else {
        PLUGIN_DECISION_DENY
    };
    debug_assert_eq!(decision == PLUGIN_DECISION_PASS, input.has_artifact);
    debug_assert_eq!(diagnostics.is_empty(), input.has_artifact);
    Ok(record("plugin-install-receipt-v1", vec![
        string(PLUGIN_INSTALL_RECEIPT_SCHEMA),
        tagged_text(molten_preserves_core::view::FieldLabel("decision"), decision),
        tagged_text(molten_preserves_core::view::FieldLabel("plugin"), &manifest.plugin_ref),
        tagged_text(molten_preserves_core::view::FieldLabel("manifest"), &manifest.manifest_ref),
        tagged_text(molten_preserves_core::view::FieldLabel("artifact"), &manifest.artifact_ref),
        tagged("diagnostics", texts(&diagnostics)),
        checks_value(&[
            ("canonical-install", PLUGIN_DECISION_PASS),
            ("artifact-backed", PLUGIN_DECISION_PASS),
            ("artifact-present", status(input.has_artifact)),
            ("activation-separate", PLUGIN_DECISION_PASS),
            ("no-code-loaded", PLUGIN_DECISION_PASS),
        ]),
    ]))
}

// r[impl molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
pub fn parse_plugin_install_receipt(value: &PackedValue) -> Result<PluginInstallReceipt> {
    let context = molten_preserves_core::view::FieldLabel("plugin install receipt");
    let fields = molten_preserves_core::view::simple_record_fields(value, "plugin-install-receipt-v1", 7)?;
    pick::schema(&fields[0], PLUGIN_INSTALL_RECEIPT_SCHEMA, context)?;
    let diagnostics = pick::tagged_texts(&fields[5], "diagnostics")?;
    let checks = pick::checks(&fields[6])?;
    rule::check_status(
        &checks,
        rule::ExpectedCheck {
            name: "canonical-install",
            status: PLUGIN_DECISION_PASS,
        },
        context,
    )?;
    rule::check_status(
        &checks,
        rule::ExpectedCheck {
            name: "activation-separate",
            status: PLUGIN_DECISION_PASS,
        },
        context,
    )?;
    let decision = pick::tagged_decision(&fields[1], "decision")?;
    rule::coherence(&decision, &checks, &diagnostics, context)?;
    debug_assert!(!decision.is_empty());
    debug_assert!(!checks.is_empty());
    Ok(PluginInstallReceipt {
        receipt_ref: canonical_hash(value),
        decision,
        plugin_ref: pick::tagged_ref(&fields[2], "plugin")?,
        manifest_ref: pick::tagged_ref(&fields[3], "manifest")?,
        artifact_ref: pick::tagged_ref(&fields[4], "artifact")?,
        diagnostics,
        value: value.clone(),
    })
}

fn collect_missing_refs(
    required_refs: &[String],
    supplied_refs: &[String],
    label: &str,
    diagnostics: &mut impl PushLimited<String>,
) -> Result<()> {
    let mut sink = DiagnosticSink::new(diagnostics, MAX_PLUGIN_DIAGNOSTICS, "plugin permission diagnostics");
    for value in required_refs.iter().filter(|value| !supplied_refs.contains(value)) {
        sink.push(format!("plugin missing current {label} ref {value}"))?;
    }
    Ok(())
}

fn permission_diagnostics(manifest: &PluginManifest, input: &PermissionReviewInput<'_>) -> Result<Vec<String>> {
    let mut diagnostics = Vec::new();
    collect_missing_refs(&manifest.policy_refs, input.policy_refs, "policy", &mut diagnostics)?;
    collect_missing_refs(&manifest.resource_refs, input.resource_refs, "resource", &mut diagnostics)?;
    collect_missing_refs(&manifest.supply_chain_refs, input.supply_chain_refs, "supply-chain", &mut diagnostics)?;
    let mut sink = DiagnosticSink::new(&mut diagnostics, MAX_PLUGIN_DIAGNOSTICS, "plugin permission diagnostics");
    if input.authority_refs.is_empty() {
        sink.push("plugin activation requires explicit authority evidence")?;
    }
    if input.effect_receipt_refs.is_empty() {
        sink.push("plugin activation requires effect-handle boundary evidence")?;
    }
    Ok(diagnostics)
}

/// The permission receipt: it passes only with authority and effect-boundary evidence and every
/// policy, resource, and supply-chain ref the manifest declares.
// r[impl molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
pub fn plugin_permission_receipt_value(input: &PermissionReviewInput<'_>) -> Result<PackedValue> {
    let manifest = parse_plugin_manifest(input.manifest_value)?;
    rule::references(input.authority_refs, "plugin authority ref")?;
    rule::references(input.policy_refs, "plugin policy review ref")?;
    rule::references(input.resource_refs, "plugin resource review ref")?;
    rule::references(input.effect_receipt_refs, "plugin effect receipt ref")?;
    rule::references(input.supply_chain_refs, "plugin supply-chain review ref")?;
    let diagnostics = permission_diagnostics(&manifest, input)?;
    debug_assert!(!manifest.plugin_ref.is_empty());
    debug_assert!(!manifest.manifest_ref.is_empty());
    Ok(record("plugin-permission-receipt-v1", vec![
        string(PLUGIN_PERMISSION_RECEIPT_SCHEMA),
        tagged_text(molten_preserves_core::view::FieldLabel("decision"), verdict_of(&diagnostics)),
        tagged_text(molten_preserves_core::view::FieldLabel("plugin"), &manifest.plugin_ref),
        tagged_text(molten_preserves_core::view::FieldLabel("manifest"), &manifest.manifest_ref),
        tagged("authority", refs_sequence(input.authority_refs)),
        tagged("policy", refs_sequence(input.policy_refs)),
        tagged("resource", refs_sequence(input.resource_refs)),
        tagged("effects", refs_sequence(input.effect_receipt_refs)),
        tagged("supply-chain", refs_sequence(input.supply_chain_refs)),
        tagged("diagnostics", texts(&diagnostics)),
        checks_value(&[
            ("install-not-authority", PLUGIN_DECISION_PASS),
            ("authority-present", status(!input.authority_refs.is_empty())),
            ("policy-current", status(rule::contains_all(input.policy_refs, &manifest.policy_refs))),
            ("resource-bound", status(rule::contains_all(input.resource_refs, &manifest.resource_refs))),
            (
                "supply-chain-current",
                status(rule::contains_all(input.supply_chain_refs, &manifest.supply_chain_refs)),
            ),
            ("effect-handle-boundary", status(!input.effect_receipt_refs.is_empty())),
            ("no-ambient-authority", PLUGIN_DECISION_PASS),
        ]),
    ]))
}

// r[impl molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
pub fn parse_plugin_permission_receipt(value: &PackedValue) -> Result<PluginPermissionReceipt> {
    let context = molten_preserves_core::view::FieldLabel("plugin permission receipt");
    let fields = molten_preserves_core::view::simple_record_fields(value, "plugin-permission-receipt-v1", 11)?;
    pick::schema(&fields[0], PLUGIN_PERMISSION_RECEIPT_SCHEMA, context)?;
    let checks = pick::checks(&fields[10])?;
    rule::check_status(
        &checks,
        rule::ExpectedCheck {
            name: "install-not-authority",
            status: PLUGIN_DECISION_PASS,
        },
        context,
    )?;
    rule::check_present(&checks, "effect-handle-boundary", context)?;
    let decision = pick::tagged_decision(&fields[1], "decision")?;
    let diagnostics = pick::tagged_texts(&fields[9], "diagnostics")?;
    rule::coherence(&decision, &checks, &diagnostics, context)?;
    debug_assert!(!decision.is_empty());
    debug_assert!(!checks.is_empty());
    Ok(PluginPermissionReceipt {
        receipt_ref: canonical_hash(value),
        decision,
        plugin_ref: pick::tagged_ref(&fields[2], "plugin")?,
        manifest_ref: pick::tagged_ref(&fields[3], "manifest")?,
        diagnostics,
        value: value.clone(),
    })
}
