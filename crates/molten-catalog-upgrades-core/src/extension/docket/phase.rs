//! Lifecycle callback receipts and host ABI results.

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
pub struct LifecycleReceiptInput<'a> {
    pub operation: &'a str,
    pub manifest_value: &'a PackedValue,
    pub permission_receipt_ref: &'a str,
    pub executor_receipt_ref: &'a str,
    pub authority_refs: &'a [String],
    pub resource_refs: &'a [String],
    pub effect_receipt_refs: &'a [String],
    pub diagnostics: &'a [String],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginLifecycleReceipt {
    pub receipt_ref: String,
    pub operation: String,
    pub decision: String,
    pub plugin_ref: String,
    pub manifest_ref: String,
    pub diagnostics: Vec<String>,
    pub value: PackedValue,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HostAbiResultInput<'a> {
    pub status: &'a str,
    pub payload_ref: Option<&'a str>,
    pub error: Option<&'a str>,
}

fn lifecycle_diagnostics(input: &LifecycleReceiptInput<'_>, is_declared_callback: bool) -> Result<Vec<String>> {
    let mut diagnostics = input.diagnostics.to_vec();
    let mut sink = DiagnosticSink::new(&mut diagnostics, MAX_PLUGIN_DIAGNOSTICS, "plugin lifecycle diagnostics");
    if !is_declared_callback {
        sink.push(format!("plugin lifecycle operation {} is not declared", input.operation))?;
    }
    if input.authority_refs.is_empty() {
        sink.push("plugin lifecycle requires authority evidence")?;
    }
    if input.resource_refs.is_empty() {
        sink.push("plugin lifecycle requires resource evidence")?;
    }
    if input.effect_receipt_refs.is_empty() {
        sink.push("plugin lifecycle requires effect receipt evidence")?;
    }
    Ok(diagnostics)
}

/// The lifecycle receipt of one callback: it passes only for a declared callback with authority,
/// resource, and effect evidence and no caller diagnostics.
// r[impl molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
pub fn plugin_lifecycle_receipt_value(input: &LifecycleReceiptInput<'_>) -> Result<PackedValue> {
    let manifest = parse_plugin_manifest(input.manifest_value)?;
    rule::lifecycle_operation(input.operation)?;
    rule::reference(
        input.permission_receipt_ref,
        molten_preserves_core::view::FieldLabel("plugin permission receipt ref"),
    )?;
    rule::reference(
        input.executor_receipt_ref,
        molten_preserves_core::view::FieldLabel("plugin executor receipt ref"),
    )?;
    rule::references(input.authority_refs, "plugin lifecycle authority ref")?;
    rule::references(input.resource_refs, "plugin lifecycle resource ref")?;
    rule::references(input.effect_receipt_refs, "plugin lifecycle effect ref")?;
    rule::diagnostics(input.diagnostics)?;
    let is_declared_callback = manifest.lifecycle_callbacks.iter().any(|callback| callback == input.operation);
    let diagnostics = lifecycle_diagnostics(input, is_declared_callback)?;
    debug_assert!(!manifest.plugin_ref.is_empty());
    debug_assert!(!input.operation.is_empty());
    Ok(record("plugin-lifecycle-receipt-v1", vec![
        string(PLUGIN_LIFECYCLE_RECEIPT_SCHEMA),
        tagged_text(molten_preserves_core::view::FieldLabel("operation"), input.operation),
        tagged_text(molten_preserves_core::view::FieldLabel("decision"), verdict_of(&diagnostics)),
        tagged_text(molten_preserves_core::view::FieldLabel("plugin"), &manifest.plugin_ref),
        tagged_text(molten_preserves_core::view::FieldLabel("manifest"), &manifest.manifest_ref),
        tagged_text(molten_preserves_core::view::FieldLabel("executor"), input.executor_receipt_ref),
        tagged("authority", refs_sequence(input.authority_refs)),
        tagged("resource", refs_sequence(input.resource_refs)),
        tagged("effects", refs_sequence(input.effect_receipt_refs)),
        tagged("diagnostics", texts(&diagnostics)),
        checks_value(&[
            ("canonical-lifecycle", PLUGIN_DECISION_PASS),
            ("declared-callback", status(is_declared_callback)),
            ("executor-boundary", PLUGIN_DECISION_PASS),
            ("authority-present", status(!input.authority_refs.is_empty())),
            ("resource-bound", status(!input.resource_refs.is_empty())),
            ("effect-boundary", status(!input.effect_receipt_refs.is_empty())),
            ("failure-isolated", PLUGIN_DECISION_PASS),
        ]),
    ]))
}

// r[impl molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
pub fn parse_plugin_lifecycle_receipt(value: &PackedValue) -> Result<PluginLifecycleReceipt> {
    let context = molten_preserves_core::view::FieldLabel("plugin lifecycle receipt");
    let fields = molten_preserves_core::view::simple_record_fields(value, "plugin-lifecycle-receipt-v1", 11)?;
    pick::schema(&fields[0], PLUGIN_LIFECYCLE_RECEIPT_SCHEMA, context)?;
    let checks = pick::checks(&fields[10])?;
    rule::check_status(
        &checks,
        rule::ExpectedCheck {
            name: "canonical-lifecycle",
            status: PLUGIN_DECISION_PASS,
        },
        context,
    )?;
    rule::check_status(
        &checks,
        rule::ExpectedCheck {
            name: "executor-boundary",
            status: PLUGIN_DECISION_PASS,
        },
        context,
    )?;
    let decision = pick::tagged_decision(&fields[2], "decision")?;
    let diagnostics = pick::tagged_texts(&fields[9], "diagnostics")?;
    rule::coherence(&decision, &checks, &diagnostics, context)?;
    debug_assert!(!decision.is_empty());
    debug_assert!(!checks.is_empty());
    Ok(PluginLifecycleReceipt {
        receipt_ref: canonical_hash(value),
        operation: pick::tagged_text(&fields[1], "operation")?,
        decision,
        plugin_ref: pick::tagged_ref(&fields[3], "plugin")?,
        manifest_ref: pick::tagged_ref(&fields[4], "manifest")?,
        diagnostics,
        value: value.clone(),
    })
}

/// A host ABI result: `ok` with an optional payload ref, or `error` with an explicit message.
// r[impl molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
pub fn plugin_host_abi_result_value(input: &HostAbiResultInput<'_>) -> Result<PackedValue> {
    rule::host_abi_status(input.status)?;
    rule::optional_reference(input.payload_ref, "plugin ABI payload ref")?;
    if input.status == "ok" && input.error.is_some() {
        return Err(KernelError::invalid_harness("successful plugin ABI result must not carry an error"));
    }
    if input.status == "error" && input.error.is_none() {
        return Err(KernelError::invalid_harness("error plugin ABI result requires an error message"));
    }
    debug_assert!(input.status != "ok" || input.error.is_none());
    debug_assert!(input.status != "error" || input.error.is_some());
    Ok(record("plugin-host-abi-result-v1", vec![
        string(PLUGIN_HOST_ABI_RESULT_SCHEMA),
        tagged_text(molten_preserves_core::view::FieldLabel("abi"), PLUGIN_HOST_ABI_SCHEMA),
        tagged_text(molten_preserves_core::view::FieldLabel("status"), input.status),
        tagged("payload", optional_ref_value(input.payload_ref)),
        tagged("error", optional_ref_value(input.error)),
        checks_value(&[
            ("canonical-preserves-result", PLUGIN_DECISION_PASS),
            ("error-is-explicit", status(input.status != "error" || input.error.is_some())),
        ]),
    ]))
}
