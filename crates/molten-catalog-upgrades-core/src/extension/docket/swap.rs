//! Upgrade receipts: the same plugin id, the same host ABI, no dropped schema, and rollback
//! cleanup evidence.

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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UpgradeReceiptInput<'a> {
    pub old_manifest_value: &'a PackedValue,
    pub new_manifest_value: &'a PackedValue,
    pub rollback_ref: &'a str,
    pub cleanup_refs: &'a [String],
    pub diagnostics: &'a [String],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginUpgradeReceipt {
    pub receipt_ref: String,
    pub decision: String,
    pub old_manifest_ref: String,
    pub new_manifest_ref: String,
    pub diagnostics: Vec<String>,
    pub value: PackedValue,
}

/// Which compatibility requirements an upgrade meets.
struct Compatibility {
    has_same_plugin: bool,
    has_compatible_abi: bool,
    has_compatible_schemas: bool,
    has_cleanup: bool,
}

impl Compatibility {
    fn of(old: &PluginManifest, new: &PluginManifest, input: &UpgradeReceiptInput<'_>) -> Self {
        Self {
            has_same_plugin: old.plugin_id == new.plugin_id,
            has_compatible_abi: old.abi == new.abi,
            has_compatible_schemas: rule::contains_all(&new.schema_refs, &old.schema_refs),
            has_cleanup: !input.cleanup_refs.is_empty(),
        }
    }

    fn diagnostics(&self, supplied: &[String]) -> Result<Vec<String>> {
        let mut diagnostics = supplied.to_vec();
        let mut sink = DiagnosticSink::new(&mut diagnostics, MAX_PLUGIN_DIAGNOSTICS, "plugin upgrade diagnostics");
        if !self.has_same_plugin {
            sink.push("plugin upgrade cannot change plugin id")?;
        }
        if !self.has_compatible_abi {
            sink.push("plugin upgrade ABI is incompatible")?;
        }
        if !self.has_compatible_schemas {
            sink.push("plugin upgrade drops required schema refs")?;
        }
        if !self.has_cleanup {
            sink.push("plugin upgrade requires rollback/cleanup evidence")?;
        }
        Ok(diagnostics)
    }
}

// r[impl molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
pub fn plugin_upgrade_receipt_value(input: &UpgradeReceiptInput<'_>) -> Result<PackedValue> {
    let old_manifest = parse_plugin_manifest(input.old_manifest_value)?;
    let new_manifest = parse_plugin_manifest(input.new_manifest_value)?;
    rule::reference(input.rollback_ref, molten_preserves_core::view::FieldLabel("plugin upgrade rollback ref"))?;
    rule::references(input.cleanup_refs, "plugin upgrade cleanup ref")?;
    rule::diagnostics(input.diagnostics)?;
    let compatibility = Compatibility::of(&old_manifest, &new_manifest, input);
    let diagnostics = compatibility.diagnostics(input.diagnostics)?;
    debug_assert!(!old_manifest.manifest_ref.is_empty());
    debug_assert!(!new_manifest.manifest_ref.is_empty());
    Ok(record("plugin-upgrade-receipt-v1", vec![
        string(PLUGIN_UPGRADE_RECEIPT_SCHEMA),
        tagged_text(molten_preserves_core::view::FieldLabel("decision"), verdict_of(&diagnostics)),
        tagged_text(molten_preserves_core::view::FieldLabel("old-manifest"), &old_manifest.manifest_ref),
        tagged_text(molten_preserves_core::view::FieldLabel("new-manifest"), &new_manifest.manifest_ref),
        tagged_text(molten_preserves_core::view::FieldLabel("rollback"), input.rollback_ref),
        tagged("cleanup", refs_sequence(input.cleanup_refs)),
        tagged("diagnostics", texts(&diagnostics)),
        checks_value(&[
            ("canonical-upgrade", PLUGIN_DECISION_PASS),
            ("same-plugin", status(compatibility.has_same_plugin)),
            ("abi-compatible", status(compatibility.has_compatible_abi)),
            ("schema-compatible", status(compatibility.has_compatible_schemas)),
            ("rollback-bound", status(compatibility.has_cleanup)),
        ]),
    ]))
}

// r[impl molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
pub fn parse_plugin_upgrade_receipt(value: &PackedValue) -> Result<PluginUpgradeReceipt> {
    let context = molten_preserves_core::view::FieldLabel("plugin upgrade receipt");
    let fields = molten_preserves_core::view::simple_record_fields(value, "plugin-upgrade-receipt-v1", 8)?;
    pick::schema(&fields[0], PLUGIN_UPGRADE_RECEIPT_SCHEMA, context)?;
    let checks = pick::checks(&fields[7])?;
    rule::check_status(
        &checks,
        rule::ExpectedCheck {
            name: "canonical-upgrade",
            status: PLUGIN_DECISION_PASS,
        },
        context,
    )?;
    let decision = pick::tagged_decision(&fields[1], "decision")?;
    let diagnostics = pick::tagged_texts(&fields[6], "diagnostics")?;
    rule::coherence(&decision, &checks, &diagnostics, context)?;
    debug_assert!(!decision.is_empty());
    debug_assert!(!checks.is_empty());
    Ok(PluginUpgradeReceipt {
        receipt_ref: canonical_hash(value),
        decision,
        old_manifest_ref: pick::tagged_ref(&fields[2], "old-manifest")?,
        new_manifest_ref: pick::tagged_ref(&fields[3], "new-manifest")?,
        diagnostics,
        value: value.clone(),
    })
}
