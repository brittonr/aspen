//! Non-normative one-line summaries of plugin artifacts, and the fixture trace report.

use molten_preserves_core::build::*;
use molten_preserves_core::model::*;

use crate::extension::vocab::*;
use crate::extension::wire::emit::*;
use crate::extension::wire::*;
use crate::extension::*;
use crate::failure::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// The receipt refs of one complete fixture trace.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PluginFixtureReportInput<'a> {
    pub manifest_ref: &'a str,
    pub install_receipt_ref: &'a str,
    pub permission_receipt_ref: &'a str,
    pub start_receipt_ref: &'a str,
    pub hostcall_receipt_ref: &'a str,
    pub health_receipt_ref: &'a str,
    pub stop_receipt_ref: &'a str,
    pub removal_receipt_ref: &'a str,
    pub upgrade_receipt_ref: &'a str,
}

/// The ref of a fixture seed labelled `label`.
pub fn fixture_seed_ref(label: &str) -> String {
    canonical_hash(&record("plugin-ref", vec![string(label)]))
}

/// The `plugin-fixture-report-v1` record of a passing fixture trace.
// r[impl molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
pub fn plugin_fixture_report_value(input: &PluginFixtureReportInput<'_>) -> Result<PackedValue> {
    let refs = [
        ("manifest", input.manifest_ref),
        ("install", input.install_receipt_ref),
        ("permission", input.permission_receipt_ref),
        ("start", input.start_receipt_ref),
        ("hostcall", input.hostcall_receipt_ref),
        ("health", input.health_receipt_ref),
        ("stop", input.stop_receipt_ref),
        ("removal", input.removal_receipt_ref),
        ("upgrade", input.upgrade_receipt_ref),
    ];
    let mut fields = Vec::with_capacity(refs.len().saturating_add(2));
    fields.push(string(PLUGIN_FIXTURE_REPORT_SCHEMA));
    fields.push(tagged_text(molten_preserves_core::view::FieldLabel("decision"), PLUGIN_DECISION_PASS));
    for (label, reference) in refs {
        rule::reference(reference, molten_preserves_core::view::FieldLabel("plugin fixture report ref"))?;
        fields.push(tagged_text(molten_preserves_core::view::FieldLabel(label), reference));
    }
    debug_assert_eq!(fields.len(), refs.len().saturating_add(2));
    debug_assert!(!input.manifest_ref.is_empty());
    Ok(record("plugin-fixture-report-v1", fields))
}

fn grant_or_manifest_summary(value: &PackedValue) -> Option<String> {
    if let Ok(grant) = parse_plugin_capability_grant(value) {
        let (reference, plugin, operation, revoked) =
            (grant.grant_ref, grant.plugin_id, grant.operation, grant.revoked);
        return Some(format!(
            "plugin capability grant ref={reference} plugin={plugin} operation={operation} revoked={revoked} (summary \
             is non-normative)"
        ));
    }
    let manifest = parse_plugin_manifest(value).ok()?;
    Some(format!(
        "plugin manifest ref={} id={} artifact={} hostcalls={} lifecycle={} (summary is non-normative)",
        manifest.manifest_ref,
        manifest.plugin_id,
        manifest.artifact_ref,
        manifest.hostcall_refs.len(),
        manifest.lifecycle_callbacks.len()
    ))
}

fn activation_summary(value: &PackedValue) -> Option<String> {
    if let Ok(install) = parse_plugin_install_receipt(value) {
        debug_assert!(!install.receipt_ref.is_empty());
        return Some(format!(
            "plugin install receipt ref={} decision={} manifest={} artifact={} diagnostics={} (summary is \
             non-normative)",
            install.receipt_ref,
            install.decision,
            install.manifest_ref,
            install.artifact_ref,
            install.diagnostics.len()
        ));
    }
    if let Ok(permission) = parse_plugin_permission_receipt(value) {
        debug_assert!(!permission.receipt_ref.is_empty());
        return Some(format!(
            "plugin permission receipt ref={} decision={} manifest={} diagnostics={} (summary is non-normative)",
            permission.receipt_ref,
            permission.decision,
            permission.manifest_ref,
            permission.diagnostics.len()
        ));
    }
    let lifecycle = parse_plugin_lifecycle_receipt(value).ok()?;
    debug_assert!(!lifecycle.receipt_ref.is_empty());
    Some(format!(
        "plugin lifecycle receipt ref={} operation={} decision={} diagnostics={} (summary is non-normative)",
        lifecycle.receipt_ref,
        lifecycle.operation,
        lifecycle.decision,
        lifecycle.diagnostics.len()
    ))
}

fn use_summary(value: &PackedValue) -> Option<String> {
    if let Ok(hostcall) = parse_plugin_hostcall_receipt(value) {
        debug_assert!(!hostcall.receipt_ref.is_empty());
        return Some(format!(
            "plugin hostcall receipt ref={} manifest={} operation={} decision={} diagnostics={} (summary is \
             non-normative)",
            hostcall.receipt_ref,
            hostcall.manifest_ref,
            hostcall.operation,
            hostcall.decision,
            hostcall.diagnostics.len()
        ));
    }
    let health = parse_plugin_health_receipt(value).ok()?;
    debug_assert!(!health.receipt_ref.is_empty());
    Some(format!(
        "plugin health receipt ref={} manifest={} decision={} diagnostics={} (summary is non-normative)",
        health.receipt_ref,
        health.manifest_ref,
        health.decision,
        health.diagnostics.len()
    ))
}

fn retirement_summary(value: &PackedValue) -> Option<String> {
    if let Ok(removal) = parse_plugin_removal_receipt(value) {
        debug_assert!(!removal.receipt_ref.is_empty());
        return Some(format!(
            "plugin removal receipt ref={} manifest={} decision={} diagnostics={} (summary is non-normative)",
            removal.receipt_ref,
            removal.manifest_ref,
            removal.decision,
            removal.diagnostics.len()
        ));
    }
    let upgrade = parse_plugin_upgrade_receipt(value).ok()?;
    debug_assert!(!upgrade.receipt_ref.is_empty());
    Some(format!(
        "plugin upgrade receipt ref={} decision={} old={} new={} diagnostics={} (summary is non-normative)",
        upgrade.receipt_ref,
        upgrade.decision,
        upgrade.old_manifest_ref,
        upgrade.new_manifest_ref,
        upgrade.diagnostics.len()
    ))
}

/// The one-line operator summary of a plugin host artifact.
// r[impl molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
pub fn plugin_summary(value: &PackedValue) -> Result<String> {
    let summary = grant_or_manifest_summary(value)
        .or_else(|| activation_summary(value))
        .or_else(|| use_summary(value))
        .or_else(|| retirement_summary(value));
    if let Some(summary) = summary {
        return Ok(summary);
    }
    if value.symbol_record_fields("plugin-fixture-report-v1", PLUGIN_FIXTURE_REPORT_ARITY).is_some() {
        let reference = canonical_hash(value);
        return Ok(format!("plugin fixture report ref={reference} (summary is non-normative)"));
    }
    Err(KernelError::invalid_harness("unsupported plugin host artifact for summary"))
}
