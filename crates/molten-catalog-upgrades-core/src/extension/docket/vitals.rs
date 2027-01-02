//! Health and removal receipts: failed health isolates the plugin, and removal must retract every
//! owned service, assertion, handle, and catalog entry.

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
pub struct HealthReceiptInput<'a> {
    pub manifest_value: &'a PackedValue,
    pub lifecycle_receipt_ref: &'a str,
    pub service_refs: &'a [String],
    pub health_status: &'a str,
    pub diagnostics: &'a [String],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RemovalReceiptInput<'a> {
    pub manifest_value: &'a PackedValue,
    pub lifecycle_receipt_ref: &'a str,
    pub owned_service_refs: &'a [String],
    pub assertion_refs: &'a [String],
    pub handle_refs: &'a [String],
    pub catalog_entry_refs: &'a [String],
    pub diagnostics: &'a [String],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginHealthReceipt {
    pub receipt_ref: String,
    pub decision: String,
    pub plugin_ref: String,
    pub manifest_ref: String,
    pub diagnostics: Vec<String>,
    pub value: PackedValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginRemovalReceipt {
    pub receipt_ref: String,
    pub decision: String,
    pub plugin_ref: String,
    pub manifest_ref: String,
    pub diagnostics: Vec<String>,
    pub value: PackedValue,
}

/// The health receipt: it passes only for `healthy` with no diagnostics.
// r[impl molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
pub fn plugin_health_receipt_value(input: &HealthReceiptInput<'_>) -> Result<PackedValue> {
    let manifest = parse_plugin_manifest(input.manifest_value)?;
    rule::reference(
        input.lifecycle_receipt_ref,
        molten_preserves_core::view::FieldLabel("plugin health lifecycle receipt ref"),
    )?;
    rule::references(input.service_refs, "plugin health service ref")?;
    rule::health_status(input.health_status)?;
    rule::diagnostics(input.diagnostics)?;
    let mut diagnostics = input.diagnostics.to_vec();
    let is_healthy = input.health_status == "healthy";
    if !is_healthy && diagnostics.is_empty() {
        let diagnostic = "plugin health check failed".to_owned();
        diagnostics.push_limited(diagnostic, MAX_PLUGIN_DIAGNOSTICS, "plugin health diagnostics")?;
    }
    let decision = if is_healthy && diagnostics.is_empty() {
        PLUGIN_DECISION_PASS
    } else {
        PLUGIN_DECISION_DENY
    };
    debug_assert!(is_healthy || !diagnostics.is_empty());
    debug_assert_eq!(decision == PLUGIN_DECISION_PASS, is_healthy && diagnostics.is_empty());
    Ok(record("plugin-health-receipt-v1", vec![
        string(PLUGIN_HEALTH_RECEIPT_SCHEMA),
        tagged_text(molten_preserves_core::view::FieldLabel("decision"), decision),
        tagged_text(molten_preserves_core::view::FieldLabel("plugin"), &manifest.plugin_ref),
        tagged_text(molten_preserves_core::view::FieldLabel("manifest"), &manifest.manifest_ref),
        tagged_text(molten_preserves_core::view::FieldLabel("lifecycle"), input.lifecycle_receipt_ref),
        tagged_text(molten_preserves_core::view::FieldLabel("status"), input.health_status),
        tagged("services", refs_sequence(input.service_refs)),
        tagged("diagnostics", texts(&diagnostics)),
        checks_value(&[
            ("canonical-health", PLUGIN_DECISION_PASS),
            ("service-supervision-bound", status(!input.service_refs.is_empty())),
            ("failed-health-isolated", PLUGIN_DECISION_PASS),
            ("cleanup-required-on-failure", status(is_healthy)),
        ]),
    ]))
}

// r[impl molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
pub fn parse_plugin_health_receipt(value: &PackedValue) -> Result<PluginHealthReceipt> {
    let context = molten_preserves_core::view::FieldLabel("plugin health receipt");
    let fields = molten_preserves_core::view::simple_record_fields(value, "plugin-health-receipt-v1", 9)?;
    pick::schema(&fields[0], PLUGIN_HEALTH_RECEIPT_SCHEMA, context)?;
    let checks = pick::checks(&fields[8])?;
    rule::check_status(
        &checks,
        rule::ExpectedCheck {
            name: "canonical-health",
            status: PLUGIN_DECISION_PASS,
        },
        context,
    )?;
    rule::check_status(
        &checks,
        rule::ExpectedCheck {
            name: "failed-health-isolated",
            status: PLUGIN_DECISION_PASS,
        },
        context,
    )?;
    let decision = pick::tagged_decision(&fields[1], "decision")?;
    let diagnostics = pick::tagged_texts(&fields[7], "diagnostics")?;
    rule::coherence(&decision, &checks, &diagnostics, context)?;
    debug_assert!(!decision.is_empty());
    debug_assert!(!checks.is_empty());
    Ok(PluginHealthReceipt {
        receipt_ref: canonical_hash(value),
        decision,
        plugin_ref: pick::tagged_ref(&fields[2], "plugin")?,
        manifest_ref: pick::tagged_ref(&fields[3], "manifest")?,
        diagnostics,
        value: value.clone(),
    })
}

/// The removal receipt: it passes only when service, assertion, handle, and catalog cleanup refs
/// are all present.
// r[impl molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
pub fn plugin_removal_receipt_value(input: &RemovalReceiptInput<'_>) -> Result<PackedValue> {
    let manifest = parse_plugin_manifest(input.manifest_value)?;
    rule::reference(
        input.lifecycle_receipt_ref,
        molten_preserves_core::view::FieldLabel("plugin removal lifecycle receipt ref"),
    )?;
    rule::references(input.owned_service_refs, "plugin removal service ref")?;
    rule::references(input.assertion_refs, "plugin removal assertion ref")?;
    rule::references(input.handle_refs, "plugin removal handle ref")?;
    rule::references(input.catalog_entry_refs, "plugin removal catalog ref")?;
    rule::diagnostics(input.diagnostics)?;
    let cleanup = [
        !input.owned_service_refs.is_empty(),
        !input.assertion_refs.is_empty(),
        !input.handle_refs.is_empty(),
        !input.catalog_entry_refs.is_empty(),
    ];
    let mut diagnostics = input.diagnostics.to_vec();
    if cleanup.contains(&false) {
        let diagnostic = "plugin removal requires service/assertion/handle/catalog cleanup refs".to_owned();
        diagnostics.push_limited(diagnostic, MAX_PLUGIN_DIAGNOSTICS, "plugin removal diagnostics")?;
    }
    let [has_services, has_assertions, has_handles, has_catalog] = cleanup;
    debug_assert!(!cleanup.contains(&false) || !diagnostics.is_empty());
    debug_assert!(!manifest.plugin_ref.is_empty());
    Ok(record("plugin-removal-receipt-v1", vec![
        string(PLUGIN_REMOVAL_RECEIPT_SCHEMA),
        tagged_text(molten_preserves_core::view::FieldLabel("decision"), verdict_of(&diagnostics)),
        tagged_text(molten_preserves_core::view::FieldLabel("plugin"), &manifest.plugin_ref),
        tagged_text(molten_preserves_core::view::FieldLabel("manifest"), &manifest.manifest_ref),
        tagged_text(molten_preserves_core::view::FieldLabel("lifecycle"), input.lifecycle_receipt_ref),
        tagged("services", refs_sequence(input.owned_service_refs)),
        tagged("assertions", refs_sequence(input.assertion_refs)),
        tagged("handles", refs_sequence(input.handle_refs)),
        tagged("catalog", refs_sequence(input.catalog_entry_refs)),
        tagged("diagnostics", texts(&diagnostics)),
        checks_value(&[
            ("canonical-removal", PLUGIN_DECISION_PASS),
            ("service-retractions", status(has_services)),
            ("assertion-retractions", status(has_assertions)),
            ("handle-revocations", status(has_handles)),
            ("catalog-retractions", status(has_catalog)),
            ("complete-cleanup", status(diagnostics.is_empty())),
        ]),
    ]))
}

// r[impl molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
pub fn parse_plugin_removal_receipt(value: &PackedValue) -> Result<PluginRemovalReceipt> {
    let context = molten_preserves_core::view::FieldLabel("plugin removal receipt");
    let fields = molten_preserves_core::view::simple_record_fields(value, "plugin-removal-receipt-v1", 11)?;
    pick::schema(&fields[0], PLUGIN_REMOVAL_RECEIPT_SCHEMA, context)?;
    let checks = pick::checks(&fields[10])?;
    rule::check_status(
        &checks,
        rule::ExpectedCheck {
            name: "canonical-removal",
            status: PLUGIN_DECISION_PASS,
        },
        context,
    )?;
    rule::check_present(&checks, "complete-cleanup", context)?;
    let decision = pick::tagged_decision(&fields[1], "decision")?;
    let diagnostics = pick::tagged_texts(&fields[9], "diagnostics")?;
    rule::coherence(&decision, &checks, &diagnostics, context)?;
    debug_assert!(!decision.is_empty());
    debug_assert!(!checks.is_empty());
    Ok(PluginRemovalReceipt {
        receipt_ref: canonical_hash(value),
        decision,
        plugin_ref: pick::tagged_ref(&fields[2], "plugin")?,
        manifest_ref: pick::tagged_ref(&fields[3], "manifest")?,
        diagnostics,
        value: value.clone(),
    })
}
