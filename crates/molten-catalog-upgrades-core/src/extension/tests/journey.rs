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

pub(super) struct HealthSpec<'a> {
    pub(super) start_ref: &'a str,
    pub(super) status: &'a str,
}

pub(super) fn health_value(manifest_value: &PackedValue, spec: HealthSpec<'_>) -> PackedValue {
    let diagnostics = if spec.status == "healthy" {
        Vec::new()
    } else {
        s(&["probe failed"])
    };
    plugin_health_receipt_value(&HealthReceiptInput {
        manifest_value,
        lifecycle_receipt_ref: spec.start_ref,
        service_refs: &[r("service")],
        health_status: spec.status,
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
    let next = manifest(
        ManifestSpec {
            plugin_id: "plugin:parity",
            artifact_ref: &r("artifact-2"),
            effect: "effect",
        },
        &[],
    );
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
    let manifest_value = manifest(
        ManifestSpec {
            plugin_id: "plugin:parity",
            artifact_ref: ARTIFACT_REF,
            effect: "effect",
        },
        &[],
    );
    let manifest = parsed(&manifest_value);
    let install = parse_plugin_install_receipt(&install_value(&manifest, true)).expect("parse install");
    let permission = permission(&manifest_value);
    let start = start(&manifest_value, &permission.receipt_ref);
    let call = primitive(&manifest_value, PrimitiveSpec {
        operation: "storage.read",
        hostcall_ref: &storage_read_hostcall_ref(),
    });
    let call = parse_plugin_hostcall_receipt(&call).expect("parse hostcall");
    let health = health_value(&manifest_value, HealthSpec {
        start_ref: &start.receipt_ref,
        status: "healthy",
    });
    let health = parse_plugin_health_receipt(&health).expect("parse health");
    let removal = removal_value(&manifest_value, &start.receipt_ref, &[r("assertion")]);
    let removal = parse_plugin_removal_receipt(&removal).expect("parse removal");
    let upgrade = upgrade(&manifest_value, &removal.receipt_ref);
    assert_eq!(install.decision, PLUGIN_DECISION_PASS);
    assert_eq!(upgrade.decision, PLUGIN_DECISION_PASS);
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

#[test]
fn boundary_frames_deny_like_the_shell() {
    let [receipt_ref, contract_ref] = border::schema_refs();
    let hostcall_frame = "blake3:f537598db801bb0fa9fd5e25c67e2c383d49f2fde8924a64a2a183916440f4c2";
    let contract_frame = "blake3:479f545493f01ac6743188f971ab6563cd589ff0c2d8731e739381bdf21cb1cd";
    assert_eq!((receipt_ref.as_str(), contract_ref.as_str()), (hostcall_frame, contract_frame));
    let receipt = super::calls::denial(parse_plugin_hostcall_receipt(&molten_preserves_core::build::record(
        "plugin-hostcall-receipt-v1",
        Vec::new(),
    )));
    let want_receipt = format!(
        "plugin-hostcall-receipt schema validation deny: expected <plugin-hostcall-receipt-v1 ...> with arity 14 using schema {hostcall_frame}"
    );
    let contract = super::calls::denial(parse_plugin_contract(&molten_preserves_core::build::record(
        "plugin-extension-contract-v1",
        Vec::new(),
    )));
    let want_contract = format!(
        "plugin-extension-contract schema validation deny: expected <plugin-extension-contract-v1 ...> with arity 11 using schema {contract_frame}"
    );
    assert_eq!((receipt, contract), (want_receipt, want_contract));
}
