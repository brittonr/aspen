//! A complete receipt trace for one manifest, built from the parity-capture inputs.

use molten_preserves_core::model::*;

use super::aid::*;
use crate::extension::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// The registry artifact the base-checkout capture installed for `plugin:parity`.
pub(super) const ARTIFACT_REF: &str = "blake3:0bc9d578a930301ad7e4b83ab565e480e07cf3eeb28da569a96f34033df4a125";

pub(super) struct Trace {
    pub(super) manifest_value: PackedValue,
    pub(super) manifest: PluginManifest,
    pub(super) install: PluginInstallReceipt,
    pub(super) permission: PluginPermissionReceipt,
    pub(super) start: PluginLifecycleReceipt,
    pub(super) call: PluginHostcallReceipt,
    pub(super) health: PluginHealthReceipt,
    pub(super) removal: PluginRemovalReceipt,
    pub(super) upgrade: PluginUpgradeReceipt,
}

pub(super) fn install_value(manifest: &PluginManifest, has_artifact: bool) -> PackedValue {
    plugin_install_receipt_value(&PluginInstallInput { manifest, has_artifact }).expect("install")
}

fn permission(manifest_value: &PackedValue) -> PluginPermissionReceipt {
    let value = plugin_permission_receipt_value(&PermissionReviewInput {
        manifest_value,
        authority_refs: &[r("authority")],
        policy_refs: &[r("policy")],
        resource_refs: &[r("resource")],
        effect_receipt_refs: &[r("effect-receipt")],
        supply_chain_refs: &[r("supply")],
    })
    .expect("permission");
    parse_plugin_permission_receipt(&value).expect("parse permission")
}

fn start(manifest_value: &PackedValue, permission_ref: &str) -> PluginLifecycleReceipt {
    let value = plugin_lifecycle_receipt_value(&LifecycleReceiptInput {
        operation: "start",
        manifest_value,
        permission_receipt_ref: permission_ref,
        executor_receipt_ref: &r("executor"),
        authority_refs: &[r("authority")],
        resource_refs: &[r("resource")],
        effect_receipt_refs: &[r("effect-receipt")],
        diagnostics: &[],
    })
    .expect("start");
    parse_plugin_lifecycle_receipt(&value).expect("parse start")
}

pub(super) fn health_value(manifest_value: &PackedValue, start_ref: &str, status: &str) -> PackedValue {
    let diagnostics = if status == "healthy" {
        Vec::new()
    } else {
        s(&["probe failed"])
    };
    plugin_health_receipt_value(&HealthReceiptInput {
        manifest_value,
        lifecycle_receipt_ref: start_ref,
        service_refs: &[r("service")],
        health_status: status,
        diagnostics: &diagnostics,
    })
    .expect("health")
}

pub(super) fn removal_value(manifest_value: &PackedValue, start_ref: &str, assertion_refs: &[String]) -> PackedValue {
    plugin_removal_receipt_value(&RemovalReceiptInput {
        manifest_value,
        lifecycle_receipt_ref: start_ref,
        owned_service_refs: &[r("service")],
        assertion_refs,
        handle_refs: &[r("handle")],
        catalog_entry_refs: &[r("catalog")],
        diagnostics: &[],
    })
    .expect("removal")
}

fn upgrade(manifest_value: &PackedValue, cleanup_ref: &str) -> PluginUpgradeReceipt {
    let next = manifest("plugin:parity", &r("artifact-2"), &[], "effect");
    let value = plugin_upgrade_receipt_value(&UpgradeReceiptInput {
        old_manifest_value: manifest_value,
        new_manifest_value: &next,
        rollback_ref: &r("rollback"),
        cleanup_refs: &[cleanup_ref.to_owned()],
        diagnostics: &[],
    })
    .expect("upgrade");
    parse_plugin_upgrade_receipt(&value).expect("parse upgrade")
}

pub(super) fn trace() -> Trace {
    let manifest_value = manifest("plugin:parity", ARTIFACT_REF, &[], "effect");
    let manifest = parsed(&manifest_value);
    let install = parse_plugin_install_receipt(&install_value(&manifest, true)).expect("parse install");
    let permission = permission(&manifest_value);
    let start = start(&manifest_value, &permission.receipt_ref);
    let call = primitive(&manifest_value, "storage.read", &storage_read_hostcall_ref());
    let call = parse_plugin_hostcall_receipt(&call).expect("parse hostcall");
    let health = health_value(&manifest_value, &start.receipt_ref, "healthy");
    let health = parse_plugin_health_receipt(&health).expect("parse health");
    let removal = removal_value(&manifest_value, &start.receipt_ref, &[r("assertion")]);
    let removal = parse_plugin_removal_receipt(&removal).expect("parse removal");
    let upgrade = upgrade(&manifest_value, &removal.receipt_ref);
    Trace {
        manifest_value,
        manifest,
        install,
        permission,
        start,
        call,
        health,
        removal,
        upgrade,
    }
}

impl Trace {
    /// Every receipt of the trace, for `kind`.
    pub(super) fn input(&self, kind: PluginLifecycleEvaluationKind) -> PluginLifecycleStateInput<'_> {
        PluginLifecycleStateInput {
            evaluation_kind: kind,
            manifest: &self.manifest,
            install: Some(&self.install),
            permission: Some(&self.permission),
            activation: Some(&self.start),
            hostcall: Some(&self.call),
            health: Some(&self.health),
            removal: Some(&self.removal),
            upgrade: Some(&self.upgrade),
            negotiation: None,
            compatibility: None,
            recovery_receipt_ref: None,
        }
    }
}
