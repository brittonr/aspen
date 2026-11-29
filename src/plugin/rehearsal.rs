//! The deterministic local plugin fixture: install an executor artifact, run one complete receipt
//! trace through the kernel, import every receipt into the ledger, and report it.

use molten_catalog_upgrades_core::plugin::*;
use molten_catalog_upgrades_core::*;
use molten_preserves_core::model::*;

use crate::error::*;

type IoValue = preserves::IOValue;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginFixtureRun {
    pub decision: String,
    pub manifest_ref: String,
    pub install_receipt_ref: String,
    pub permission_receipt_ref: String,
    pub start_receipt_ref: String,
    pub hostcall_receipt_ref: String,
    pub health_receipt_ref: String,
    pub stop_receipt_ref: String,
    pub removal_receipt_ref: String,
    pub upgrade_receipt_ref: String,
    pub report_value: IoValue,
    pub evidence_values: Vec<IoValue>,
}

/// The refs every fixture step binds.
pub(super) struct SeedRefs {
    pub(super) policy_ref: String,
    pub(super) resource_ref: String,
    pub(super) schema_ref: String,
    pub(super) effect_manifest_ref: String,
    pub(super) supply_chain_ref: String,
    pub(super) authority_ref: String,
    pub(super) executor_ref: String,
    pub(super) effect_receipt_ref: String,
    pub(super) call_ref: String,
}

pub(super) fn seed_refs() -> SeedRefs {
    SeedRefs {
        policy_ref: fixture_seed_ref("policy"),
        resource_ref: fixture_seed_ref("resource"),
        schema_ref: fixture_seed_ref("schema"),
        effect_manifest_ref: fixture_seed_ref("effect-manifest"),
        supply_chain_ref: fixture_seed_ref("supply-chain"),
        authority_ref: fixture_seed_ref("authority"),
        executor_ref: fixture_seed_ref("executor-preflight"),
        effect_receipt_ref: fixture_seed_ref("effect-receipt"),
        call_ref: plugin::storage_read_hostcall_ref(),
    }
}

/// Installs a reviewed executor artifact with `payload` and returns the manifest that declares it.
pub(super) fn executor_manifest(registry: &std::path::Path, seed: &SeedRefs, payload: &str) -> Result<PackedValue> {
    let installed = crate::artifacts::install_artifact(registry, &crate::artifacts::ArtifactInstallInput {
        kind: "plugin-executor".to_string(),
        payload: crate::preserves_rail::record("reviewed-plugin-executor", vec![crate::preserves_rail::string(
            payload,
        )]),
        schema_refs: vec![seed.schema_ref.clone()],
        dependency_refs: Vec::new(),
        effect_manifest_ref: Some(seed.effect_manifest_ref.clone()),
        policy_refs: vec![seed.policy_ref.clone()],
        evidence_refs: vec![seed.supply_chain_ref.clone()],
        installer_ref: seed.authority_ref.clone(),
        capability_refs: vec![seed.authority_ref.clone()],
    })?;
    let callbacks = ["init", "start", "health", "stop", "remove"].map(str::to_owned);
    Ok(plugin::plugin_manifest_value(&plugin::PluginManifestInput {
        plugin_id: "plugin:minimal",
        artifact_ref: &installed.artifact_ref,
        abi: plugin::PLUGIN_HOST_ABI_VERSION,
        lifecycle_callbacks: &callbacks,
        effect_manifest_refs: core::slice::from_ref(&seed.effect_manifest_ref),
        hostcall_refs: core::slice::from_ref(&seed.call_ref),
        schema_refs: core::slice::from_ref(&seed.schema_ref),
        policy_refs: core::slice::from_ref(&seed.policy_ref),
        resource_refs: core::slice::from_ref(&seed.resource_ref),
        supply_chain_refs: core::slice::from_ref(&seed.supply_chain_ref),
        extension_contract_refs: &[],
    })?)
}

/// Runs the minimal fixture under `root`: the registry and ledger live in `root/registry` and
/// `root/ledger`.
pub fn minimal_plugin_fixture(root: &std::path::Path) -> Result<PluginFixtureRun> {
    let registry = root.join("registry");
    let seed = seed_refs();
    let manifest_value = executor_manifest(&registry, &seed, "minimal")?;
    let manifest = plugin::parse_plugin_manifest(&manifest_value)?;
    let trace = super::stages::run(&registry, &manifest, &manifest_value, &seed)?;
    let lifecycle = plugin::evaluate_plugin_lifecycle_state(&trace.complete_trace_input(&manifest))?;
    let evidence_values = trace.evidence(&manifest_value)?;
    for value in &evidence_values {
        crate::ledger::import_artifact(&root.join("ledger"), value)?;
    }
    let report = plugin::plugin_fixture_report_value(&trace.report_input(&manifest.manifest_ref))?;
    Ok(PluginFixtureRun {
        decision: trace.decision(&lifecycle.decision),
        manifest_ref: manifest.manifest_ref,
        install_receipt_ref: trace.install.receipt_ref,
        permission_receipt_ref: trace.permission.receipt_ref,
        start_receipt_ref: trace.life.start.receipt_ref,
        hostcall_receipt_ref: trace.call.receipt_ref,
        health_receipt_ref: trace.health.receipt_ref,
        stop_receipt_ref: trace.life.stop.receipt_ref,
        removal_receipt_ref: trace.removal.receipt_ref,
        upgrade_receipt_ref: trace.upgrade.receipt_ref,
        report_value: crate::preserves_rail::iovalue_from_packed(&report)?,
        evidence_values,
    })
}
