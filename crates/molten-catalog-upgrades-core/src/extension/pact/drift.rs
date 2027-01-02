//! Contract compatibility receipts for a manifest upgrade.

use molten_preserves_core::bounded::*;
use molten_preserves_core::build::*;
use molten_preserves_core::model::*;
use molten_preserves_core::schema::*;

use super::terms::*;
use super::*;
use crate::extension::docket::charter::*;
use crate::extension::vocab::*;
use crate::extension::wire::emit::*;
use crate::extension::wire::*;
use crate::failure::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PluginCompatibilityInput<'a> {
    pub old_manifest: &'a PluginManifest,
    pub new_manifest: &'a PluginManifest,
    pub old_contracts: &'a [PluginContract],
    pub new_contracts: &'a [PluginContract],
    pub migration_refs: &'a [String],
    pub rollback_ref: &'a str,
    pub cleanup_refs: &'a [String],
    pub production_profile: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginCompatibilityReceipt {
    pub receipt_ref: String,
    pub decision: String,
    pub old_manifest_ref: String,
    pub new_manifest_ref: String,
    pub diagnostics: Vec<String>,
    pub value: PackedValue,
}

/// The outcome of every compatibility comparison, in check order.
struct Findings {
    diagnostics: Vec<String>,
    is_retained_required: bool,
    is_compatible_versions: bool,
    is_retained_hostcalls: bool,
    is_schema_compatible: bool,
    is_requirements_compatible: bool,
    is_conformance_bound: bool,
}

fn findings(input: &PluginCompatibilityInput<'_>) -> Result<Findings> {
    let mut diagnostics = Vec::new();
    let mut sink = DiagnosticSink::new(&mut diagnostics, MAX_PLUGIN_DIAGNOSTICS, span::DIAGNOSTICS_LABEL);
    if input.old_manifest.plugin_id != input.new_manifest.plugin_id {
        sink.push("plugin extension compatibility cannot change plugin id")?;
    }
    if input.old_manifest.abi != input.new_manifest.abi {
        sink.push("plugin extension compatibility cannot change host ABI")?;
    }
    let is_retained_required = span::retained_required_contracts(input, &mut diagnostics)?;
    let is_compatible_versions = span::compatible_versions(input, &mut diagnostics)?;
    let is_retained_hostcalls = span::retained_descriptors(input, &mut diagnostics)?;
    let is_schema_compatible = span::schema_compatible(input, &mut diagnostics)?;
    let is_requirements_compatible = span::requirements_compatible(input, &mut diagnostics)?;
    let is_conformance_bound = span::conformance_bound(input, &mut diagnostics)?;
    if input.cleanup_refs.is_empty() {
        DiagnosticSink::new(&mut diagnostics, MAX_PLUGIN_DIAGNOSTICS, span::DIAGNOSTICS_LABEL)
            .push("plugin extension compatibility requires cleanup refs")?;
    }
    debug_assert!(!input.old_manifest.manifest_ref.is_empty());
    debug_assert!(!input.new_manifest.manifest_ref.is_empty());
    Ok(Findings {
        diagnostics,
        is_retained_required,
        is_compatible_versions,
        is_retained_hostcalls,
        is_schema_compatible,
        is_requirements_compatible,
        is_conformance_bound,
    })
}

/// The compatibility receipt of an upgrade from `old_manifest` to `new_manifest`.
// r[impl molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
pub fn plugin_compatibility_receipt_value(input: &PluginCompatibilityInput<'_>) -> Result<PackedValue> {
    rule::references(input.migration_refs, "plugin extension migration refs")?;
    rule::reference(input.rollback_ref, molten_preserves_core::view::FieldLabel("plugin extension rollback ref"))?;
    rule::references(input.cleanup_refs, "plugin extension cleanup refs")?;
    let found = findings(input)?;
    let (old, new) = (input.old_manifest, input.new_manifest);
    debug_assert!(!old.manifest_ref.is_empty());
    debug_assert!(!new.manifest_ref.is_empty());
    Ok(record("plugin-extension-compatibility-receipt-v1", vec![
        string(PLUGIN_EXTENSION_COMPATIBILITY_RECEIPT_SCHEMA),
        tagged_text(molten_preserves_core::view::FieldLabel("decision"), verdict_of(&found.diagnostics)),
        tagged_text(molten_preserves_core::view::FieldLabel("old-manifest"), &old.manifest_ref),
        tagged_text(molten_preserves_core::view::FieldLabel("new-manifest"), &new.manifest_ref),
        tagged("old-contracts", refs_sequence(&old.extension_contract_refs)),
        tagged("new-contracts", refs_sequence(&new.extension_contract_refs)),
        tagged("migration", refs_sequence(input.migration_refs)),
        tagged_text(molten_preserves_core::view::FieldLabel("rollback"), input.rollback_ref),
        tagged("cleanup", refs_sequence(input.cleanup_refs)),
        tagged("diagnostics", texts(&found.diagnostics)),
        checks_value(&[
            ("same-plugin", status(old.plugin_id == new.plugin_id)),
            ("host-abi-compatible", status(old.abi == new.abi)),
            ("required-extensions-retained", status(found.is_retained_required)),
            ("version-compatible", status(found.is_compatible_versions)),
            ("hostcall-descriptors-retained", status(found.is_retained_hostcalls)),
            ("schema-compatible", status(found.is_schema_compatible)),
            ("authority-resource-effect-compatible", status(found.is_requirements_compatible)),
            ("rollback-cleanup-bound", status(!input.cleanup_refs.is_empty())),
            ("conformance-bound", status(found.is_conformance_bound)),
        ]),
    ]))
}

// r[impl molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
pub fn parse_plugin_compatibility_receipt(value: &PackedValue) -> Result<PluginCompatibilityReceipt> {
    let context = molten_preserves_core::view::FieldLabel("plugin extension compatibility receipt");
    let label = "plugin-extension-compatibility-receipt-v1";
    let fields = molten_preserves_core::view::simple_record_fields(value, label, PLUGIN_COMPATIBILITY_RECEIPT_ARITY)?;
    pick::schema(&fields[0], PLUGIN_EXTENSION_COMPATIBILITY_RECEIPT_SCHEMA, context)?;
    let checks = pick::checks(&fields[10])?;
    rule::check_present(&checks, "required-extensions-retained", context)?;
    rule::check_present(&checks, "conformance-bound", context)?;
    let decision = pick::tagged_decision(&fields[1], "decision")?;
    let diagnostics = pick::tagged_texts(&fields[9], "diagnostics")?;
    rule::coherence(&decision, &checks, &diagnostics, context)?;
    debug_assert!(!decision.is_empty());
    debug_assert!(!checks.is_empty());
    Ok(PluginCompatibilityReceipt {
        receipt_ref: canonical_hash(value),
        decision,
        old_manifest_ref: pick::tagged_ref(&fields[2], "old-manifest")?,
        new_manifest_ref: pick::tagged_ref(&fields[3], "new-manifest")?,
        diagnostics,
        value: value.clone(),
    })
}
