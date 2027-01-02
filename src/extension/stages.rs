//! The fixture's receipt trace: install, permission, lifecycle callbacks, one hostcall, health,
//! removal, and an upgrade to a reinstalled executor.

use molten_catalog_upgrades_core::extension::*;
use molten_catalog_upgrades_core::*;
use molten_preserves_core::model::*;

use super::rehearsal::*;
use crate::failures::*;

/// The lifecycle callback receipts of the trace.
pub(super) struct Callbacks {
    pub(super) init: extension::PluginLifecycleReceipt,
    pub(super) start: extension::PluginLifecycleReceipt,
    pub(super) stop: extension::PluginLifecycleReceipt,
    pub(super) remove: extension::PluginLifecycleReceipt,
}

/// The receipts of one trace, and the upgraded manifest installed between removal and upgrade.
pub(super) struct Trace {
    pub(super) install: extension::PluginInstallReceipt,
    pub(super) permission: extension::PluginPermissionReceipt,
    pub(super) life: Callbacks,
    pub(super) call: extension::PluginHostcallReceipt,
    pub(super) health: extension::PluginHealthReceipt,
    pub(super) removal: extension::PluginRemovalReceipt,
    pub(super) upgrade: extension::PluginUpgradeReceipt,
    pub(super) upgraded_manifest_value: PackedValue,
}

pub(super) fn permission(manifest_value: &PackedValue, seed: &SeedRefs) -> Result<extension::PluginPermissionReceipt> {
    let value = extension::plugin_permission_receipt_value(&extension::PermissionReviewInput {
        manifest_value,
        authority_refs: core::slice::from_ref(&seed.authority_ref),
        policy_refs: core::slice::from_ref(&seed.policy_ref),
        resource_refs: core::slice::from_ref(&seed.resource_ref),
        effect_receipt_refs: core::slice::from_ref(&seed.effect_receipt_ref),
        supply_chain_refs: core::slice::from_ref(&seed.supply_chain_ref),
    })?;
    Ok(extension::parse_plugin_permission_receipt(&value)?)
}

struct CallbackSpec<'a> {
    operation: &'a str,
    permission_ref: &'a str,
}

fn callback(
    spec: CallbackSpec<'_>,
    manifest_value: &PackedValue,
    seed: &SeedRefs,
) -> Result<extension::PluginLifecycleReceipt> {
    let value = extension::plugin_lifecycle_receipt_value(&extension::LifecycleReceiptInput {
        operation: spec.operation,
        manifest_value,
        permission_receipt_ref: spec.permission_ref,
        executor_receipt_ref: &seed.executor_ref,
        authority_refs: core::slice::from_ref(&seed.authority_ref),
        resource_refs: core::slice::from_ref(&seed.resource_ref),
        effect_receipt_refs: core::slice::from_ref(&seed.effect_receipt_ref),
        diagnostics: &[],
    })?;
    Ok(extension::parse_plugin_lifecycle_receipt(&value)?)
}

pub(super) fn callbacks(manifest_value: &PackedValue, permission_ref: &str, seed: &SeedRefs) -> Result<Callbacks> {
    let run = |operation| {
        callback(
            CallbackSpec {
                operation,
                permission_ref,
            },
            manifest_value,
            seed,
        )
    };
    Ok(Callbacks {
        init: run("init")?,
        start: run("start")?,
        stop: run("stop")?,
        remove: run("remove")?,
    })
}

pub(super) fn call(manifest_value: &PackedValue, seed: &SeedRefs) -> Result<extension::PluginHostcallReceipt> {
    let value = extension::plugin_hostcall_receipt_value(&extension::HostcallReceiptInput {
        manifest_value,
        operation: "storage.read",
        hostcall_ref: &seed.call_ref,
        executor_receipt_ref: &seed.executor_ref,
        effect_receipt_ref: &seed.effect_receipt_ref,
        authority_refs: core::slice::from_ref(&seed.authority_ref),
        capability_grants: &[],
        resource_refs: core::slice::from_ref(&seed.resource_ref),
        extension_contracts: &[],
        input_schema_ref: None,
        output_schema_ref: None,
        evaluation_turn: extension::PLUGIN_INITIAL_TURN,
    })?;
    Ok(extension::parse_plugin_hostcall_receipt(&value)?)
}

pub(super) fn health(manifest_value: &PackedValue, lifecycle_ref: &str) -> Result<extension::PluginHealthReceipt> {
    let value = extension::plugin_health_receipt_value(&extension::HealthReceiptInput {
        manifest_value,
        lifecycle_receipt_ref: lifecycle_ref,
        service_refs: &[fixture_seed_ref("service-supervision")],
        health_status: "healthy",
        diagnostics: &[],
    })?;
    Ok(extension::parse_plugin_health_receipt(&value)?)
}

pub(super) fn removal(manifest_value: &PackedValue, lifecycle_ref: &str) -> Result<extension::PluginRemovalReceipt> {
    let value = extension::plugin_removal_receipt_value(&extension::RemovalReceiptInput {
        manifest_value,
        lifecycle_receipt_ref: lifecycle_ref,
        owned_service_refs: &[fixture_seed_ref("service-supervision")],
        assertion_refs: &[fixture_seed_ref("assertion-retraction")],
        handle_refs: &[fixture_seed_ref("handle-revocation")],
        catalog_entry_refs: &[fixture_seed_ref("catalog-retraction")],
        diagnostics: &[],
    })?;
    Ok(extension::parse_plugin_removal_receipt(&value)?)
}

pub(super) fn upgrade(
    old: &PackedValue,
    new: &PackedValue,
    cleanup_ref: &str,
) -> Result<extension::PluginUpgradeReceipt> {
    let value = extension::plugin_upgrade_receipt_value(&extension::UpgradeReceiptInput {
        old_manifest_value: old,
        new_manifest_value: new,
        rollback_ref: &fixture_seed_ref("rollback"),
        cleanup_refs: &[cleanup_ref.to_owned()],
        diagnostics: &[],
    })?;
    Ok(extension::parse_plugin_upgrade_receipt(&value)?)
}

pub(super) fn run(
    registry: &std::path::Path,
    manifest: &extension::PluginManifest,
    manifest_value: &PackedValue,
    seed: &SeedRefs,
) -> Result<Trace> {
    let install = super::setup::install_manifest(registry, manifest)?;
    let permission = permission(manifest_value, seed)?;
    let life = callbacks(manifest_value, &permission.receipt_ref, seed)?;
    let call = call(manifest_value, seed)?;
    let health = health(manifest_value, &life.start.receipt_ref)?;
    let removal = removal(manifest_value, &life.remove.receipt_ref)?;
    let upgraded_manifest_value = super::rehearsal::executor_manifest(registry, seed, "minimal-v2")?;
    let upgrade = upgrade(manifest_value, &upgraded_manifest_value, &removal.receipt_ref)?;
    debug_assert!(!install.receipt_ref.is_empty());
    debug_assert!(!upgrade.receipt_ref.is_empty());
    Ok(Trace {
        install,
        permission,
        life,
        call,
        health,
        removal,
        upgrade,
        upgraded_manifest_value,
    })
}

impl Trace {
    pub(super) fn complete_trace_input<'a>(
        &'a self,
        manifest: &'a extension::PluginManifest,
    ) -> extension::PluginLifecycleStateInput<'a> {
        extension::PluginLifecycleStateInput {
            evaluation_kind: extension::PluginLifecycleEvaluationKind::CompleteTrace,
            manifest,
            install: Some(&self.install),
            permission: Some(&self.permission),
            activation: Some(&self.life.start),
            hostcall: Some(&self.call),
            health: Some(&self.health),
            removal: Some(&self.removal),
            upgrade: Some(&self.upgrade),
            negotiation: None,
            compatibility: None,
            recovery_receipt_ref: None,
        }
    }

    /// The manifest and every receipt, in trace order, as ledger values.
    pub(super) fn evidence(&self, manifest_value: &PackedValue) -> Result<Vec<preserves::IOValue>> {
        [
            manifest_value,
            &self.install.value,
            &self.permission.value,
            &self.life.init.value,
            &self.life.start.value,
            &self.call.value,
            &self.health.value,
            &self.life.stop.value,
            &self.life.remove.value,
            &self.removal.value,
            &self.upgraded_manifest_value,
            &self.upgrade.value,
        ]
        .into_iter()
        .map(crate::codec::iovalue_from_packed)
        .collect()
    }

    pub(super) fn report_input<'a>(&'a self, manifest_ref: &'a str) -> extension::PluginFixtureReportInput<'a> {
        extension::PluginFixtureReportInput {
            manifest_ref,
            install_receipt_ref: &self.install.receipt_ref,
            permission_receipt_ref: &self.permission.receipt_ref,
            start_receipt_ref: &self.life.start.receipt_ref,
            hostcall_receipt_ref: &self.call.receipt_ref,
            health_receipt_ref: &self.health.receipt_ref,
            stop_receipt_ref: &self.life.stop.receipt_ref,
            removal_receipt_ref: &self.removal.receipt_ref,
            upgrade_receipt_ref: &self.upgrade.receipt_ref,
        }
    }

    /// `pass` only when every step and the lifecycle decision passed.
    pub(super) fn decision(&self, lifecycle_decision: &str) -> String {
        let decisions = [
            self.install.decision.as_str(),
            self.permission.decision.as_str(),
            self.life.init.decision.as_str(),
            self.life.start.decision.as_str(),
            self.call.decision.as_str(),
            self.health.decision.as_str(),
            self.life.stop.decision.as_str(),
            self.removal.decision.as_str(),
            self.upgrade.decision.as_str(),
            lifecycle_decision,
        ];
        let is_pass = decisions.iter().all(|decision| *decision == extension::PLUGIN_DECISION_PASS);
        let decision = if is_pass {
            extension::PLUGIN_DECISION_PASS
        } else {
            extension::PLUGIN_DECISION_DENY
        };
        debug_assert!(!lifecycle_decision.is_empty());
        debug_assert!(matches!(decision, extension::PLUGIN_DECISION_PASS | extension::PLUGIN_DECISION_DENY));
        decision.to_owned()
    }
}
