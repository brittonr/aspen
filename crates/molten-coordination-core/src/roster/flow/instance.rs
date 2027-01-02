//! Building a registry runtime from a group manifest, the built-in fixture group, and the runtime
//! readback summary.

use super::submission::CommandScreen;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

// r[impl molten.consensus.leaderless_profile_boundary]
// r[impl molten.consensus.runtime_engine_selection]
// r[impl molten.consensus.algorithm_profile_manifest]
/// Constructs the legacy deterministic model runtime.
///
/// This compatibility entry point is intentionally model-only. Production
/// callers must use `new_control_registry_production_runtime`, which fails
/// closed until a live implementation profile has accepted evidence.
pub fn new_control_registry_runtime(
    manifest_value: &molten_preserves_core::model::PackedValue,
) -> super::denial::Result<super::types::ControlRegistryRuntime> {
    new_control_registry_model_runtime(manifest_value)
}

pub fn new_control_registry_model_runtime(
    manifest_value: &molten_preserves_core::model::PackedValue,
) -> super::denial::Result<super::types::ControlRegistryRuntime> {
    new_control_registry_runtime_for_environment(manifest_value, super::backend::CONSENSUS_ENVIRONMENT_MODEL)
}

pub fn new_control_registry_production_runtime(
    manifest_value: &molten_preserves_core::model::PackedValue,
) -> super::denial::Result<super::types::ControlRegistryRuntime> {
    new_control_registry_runtime_for_environment(manifest_value, super::backend::CONSENSUS_ENVIRONMENT_PRODUCTION)
}

fn new_control_registry_runtime_for_environment(
    manifest_value: &molten_preserves_core::model::PackedValue,
    environment: &str,
) -> super::denial::Result<super::types::ControlRegistryRuntime> {
    let manifest = super::charter::parse_raft_group_manifest(manifest_value)?;
    if manifest.state_machine != super::CONTROL_REGISTRY_STATE_MACHINE {
        return Err(super::denial::RegistryError::UnsupportedStateMachine {
            state_machine: manifest.state_machine,
        });
    }
    let admission = if environment == super::backend::CONSENSUS_ENVIRONMENT_MODEL {
        super::backend::resolve_control_registry_model_engine(&manifest)?
    } else {
        super::backend::resolve_control_registry_engine(&manifest)?
    };
    if admission.decision != super::backend::ENGINE_DECISION_PASS {
        return Err(super::denial::RegistryError::ProfileNotAdmitted {
            profile: manifest.algorithm_profile,
            environment: environment.to_owned(),
            status: manifest.production_status,
            diagnostics: admission.diagnostics.join("; "),
        });
    }
    debug_assert_eq!(manifest.state_machine, super::CONTROL_REGISTRY_STATE_MACHINE);
    debug_assert_eq!(admission.decision, super::backend::ENGINE_DECISION_PASS);
    initial_control_registry_runtime(manifest)
}

fn initial_control_registry_runtime(
    manifest: super::types::RaftGroupManifest,
) -> super::denial::Result<super::types::ControlRegistryRuntime> {
    Ok(super::types::ControlRegistryRuntime {
        manifest,
        term: 1,
        committed_index: 0,
        last_log_ref: None,
        state: super::standing::initial_control_registry_state()?,
        log_entries: Vec::new(),
        commit_receipts: Vec::new(),
        registry_receipts: Vec::new(),
        predicate_receipts: Vec::new(),
    })
}

/// The built-in three-member control-registry group.
pub fn control_registry_fixture_manifest_value() -> super::denial::Result<molten_preserves_core::model::PackedValue> {
    super::charter::raft_group_manifest_value(&super::types::RaftGroupManifestInput {
        group_id: super::DEFAULT_GROUP_ID.to_owned(),
        members: vec![
            super::synthetic_ref("node-a"),
            super::synthetic_ref("node-b"),
            super::synthetic_ref("node-c"),
        ],
        state_machine: super::CONTROL_REGISTRY_STATE_MACHINE.to_owned(),
        command_schemas: super::screening::allowed_command_schemas().iter().map(|value| (*value).to_owned()).collect(),
        read_mode: super::READ_MODE_READ_INDEX.to_owned(),
        snapshot_policy_ref: super::synthetic_ref("snapshot-policy"),
        policy_refs: vec![super::synthetic_ref("raft-policy")],
        resource_refs: vec![super::synthetic_ref("raft-resource")],
    })
}

struct FixtureCommandSpec {
    operation: &'static str,
    namespace: &'static str,
    name: &'static str,
    target: &'static str,
}

fn propose_fixture_command(
    mut runtime: super::types::ControlRegistryRuntime,
    screen: &dyn CommandScreen,
    index: usize,
    spec: FixtureCommandSpec,
) -> super::denial::Result<super::types::ControlRegistryRuntime> {
    let command = super::directive::control_registry_command_value(&super::types::ControlRegistryCommandInput {
        operation: spec.operation.to_owned(),
        namespace: spec.namespace.to_owned(),
        name: spec.name.to_owned(),
        target_ref: Some(super::synthetic_ref(spec.target)),
    })?;
    let sequence = u64::try_from(index.saturating_add(1)).map_err(super::denial::RegistryError::FixtureSequence)?;
    let envelope = super::directive::raft_command_envelope_value(&super::types::RaftCommandEnvelopeInput {
        group_ref: runtime.manifest.manifest_ref.clone(),
        client_session: "client:fixture".to_owned(),
        sequence,
        command,
        authority_refs: vec![super::synthetic_ref("authority")],
        policy_refs: runtime.manifest.policy_refs.clone(),
        resource_refs: runtime.manifest.resource_refs.clone(),
        evidence_refs: vec![super::synthetic_ref("proposal-evidence")],
    })?;
    super::submission::propose_control_registry_command(&mut runtime, &envelope, screen)?;
    debug_assert!(sequence >= 1);
    debug_assert!(!runtime.manifest.manifest_ref.is_empty());
    Ok(runtime)
}

/// The fixture group after committing one protocol, one policy and one receipt-index command.
pub fn run_control_registry_fixture(
    screen: &dyn CommandScreen,
) -> super::denial::Result<super::types::ControlRegistryRuntime> {
    let mut runtime = new_control_registry_model_runtime(&control_registry_fixture_manifest_value()?)?;
    let commands = [
        FixtureCommandSpec {
            operation: "install-protocol",
            namespace: "protocol",
            name: "proto:request-response",
            target: "protocol-install",
        },
        FixtureCommandSpec {
            operation: "set-policy-version",
            namespace: "policy",
            name: "service-runtime",
            target: "policy-v1",
        },
        FixtureCommandSpec {
            operation: "set-receipt-index",
            namespace: "receipt-index",
            name: "harness-gate",
            target: "checkpoint",
        },
    ];
    for (index, spec) in commands.into_iter().enumerate() {
        runtime = propose_fixture_command(runtime, screen, index, spec)?;
    }
    debug_assert_eq!(runtime.committed_index, 3);
    debug_assert_eq!(runtime.state.entries.len(), 3);
    Ok(runtime)
}

/// One line naming the group, its profile, the resolved engine, and the committed state.
pub fn control_registry_summary(runtime: &super::types::ControlRegistryRuntime) -> String {
    let manifest = &runtime.manifest;
    let engine = super::backend::resolve_control_registry_model_engine(manifest)
        .ok()
        .and_then(|admission| admission.descriptor)
        .map_or_else(|| "unresolved".to_owned(), |descriptor| descriptor.implementation_id);
    debug_assert!(!manifest.group_id.is_empty());
    debug_assert!(!engine.is_empty());
    format!(
        "raft-control-registry group={} profile={} version={} engine={} production={} read_modes={} placement={} caveats={} committed={} entries={} state={}",
        manifest.group_id,
        manifest.algorithm_profile,
        manifest.admitted_profile_version,
        engine,
        manifest.production_status,
        manifest.read_consistency_support.join(","),
        manifest.placement_ref.as_deref().unwrap_or("none"),
        manifest.fault_model_caveats.join(","),
        runtime.committed_index,
        runtime.state.entries.len(),
        runtime.state.state_ref
    )
}
