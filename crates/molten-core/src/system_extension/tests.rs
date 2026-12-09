use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

mod gating;
mod limits;

const HASH_A: &str = "blake3:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const HASH_B: &str = "blake3:bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
const HASH_C: &str = "blake3:cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc";
const HASH_D: &str = "blake3:dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd";
const PORT_ID: &str = "molten.fabric.transport.session";
const PORT_VERSION: &str = "v1";
const OPERATION: &str = "send-envelope";
const INPUT_SCHEMA: &str = "molten.transport.input.v1";
const OUTPUT_SCHEMA: &str = "molten.transport.output.v1";
const PROFILE: &str = "fixture-transport-v1";
const CALLBACK_DEADLINE_TICKS: u64 = 10;
const SHUTDOWN_GRACE_TICKS: u64 = 20;
const MAX_INFLIGHT_BYTES_FIXTURE: u64 = 4_096;
const REQUEST_BYTES: u64 = 32;
const REQUEST_LOGICAL_TICK: u64 = 4;
const REQUEST_DEADLINE_TICK: u64 = 8;

fn descriptor() -> crate::fabric::FabricPortDescriptor {
    crate::fabric::FabricPortDescriptor {
        schema: crate::fabric::FABRIC_PORT_DESCRIPTOR_SCHEMA.to_string(),
        port_id: PORT_ID.to_string(),
        version: PORT_VERSION.to_string(),
        class: crate::fabric::FabricPortClass::Transport,
        operation_classes: vec![OPERATION.to_string()],
        input_schema_refs: vec![INPUT_SCHEMA.to_string()],
        output_schema_refs: vec![OUTPUT_SCHEMA.to_string()],
        authority_requirements: vec![crate::fabric::FabricAuthority::Transport],
        resource_requirements: vec![
            crate::fabric::FabricResource::Concurrency,
            crate::fabric::FabricResource::NetworkBytes,
        ],
        determinism: crate::fabric::DeterminismClass::ExternalEffect,
        replay: crate::fabric::ReplayClass::RecordedEffectRequired,
        implementation_profile: PROFILE.to_string(),
        conformance_refs: vec![HASH_A.to_string()],
        non_claims: crate::fabric::REQUIRED_FABRIC_NON_CLAIMS.to_vec(),
        enabled: true,
    }
}

fn requirement() -> crate::fabric::FabricPortRequirement {
    crate::fabric::FabricPortRequirement {
        port_id: PORT_ID.to_string(),
        version: PORT_VERSION.to_string(),
        class: crate::fabric::FabricPortClass::Transport,
        operation_classes: vec![OPERATION.to_string()],
        input_schema_refs: vec![INPUT_SCHEMA.to_string()],
        output_schema_refs: vec![OUTPUT_SCHEMA.to_string()],
        allowed_authorities: vec![crate::fabric::FabricAuthority::Transport],
        available_resources: vec![
            crate::fabric::FabricResource::Concurrency,
            crate::fabric::FabricResource::NetworkBytes,
        ],
        expected_determinism: crate::fabric::DeterminismClass::ExternalEffect,
        expected_replay: crate::fabric::ReplayClass::RecordedEffectRequired,
        expected_profile: PROFILE.to_string(),
    }
}

fn resources() -> ResourceEnvelope {
    ResourceEnvelope {
        max_concurrent_callbacks: 1,
        max_queued_events: 1,
        max_inflight_bytes: MAX_INFLIGHT_BYTES_FIXTURE,
        max_open_streams: 1,
        max_timers: 1,
        max_effect_requests: 2,
        callback_deadline_ticks: CALLBACK_DEADLINE_TICKS,
        shutdown_grace_ticks: SHUTDOWN_GRACE_TICKS,
        max_restart_attempts: 1,
        overload_policy: OverloadPolicy::Reject,
    }
}

fn tier_admission() -> crate::fabric::ExtensionTierAdmission {
    crate::fabric::validate_extension_tier(&crate::fabric::ExtensionTierRequest {
        tier: crate::fabric::ExtensionTier::SystemExtension,
        requested_authorities: vec![
            crate::fabric::FabricAuthority::Transport,
            crate::fabric::FabricAuthority::Resources,
            crate::fabric::FabricAuthority::Supervision,
            crate::fabric::FabricAuthority::Evidence,
        ],
        admission_evidence: crate::fabric::REQUIRED_SYSTEM_EXTENSION_EVIDENCE.to_vec(),
    })
    .expect("valid system-extension tier admission")
}

fn manifest_input() -> SystemExtensionManifestInput {
    SystemExtensionManifestInput {
        schema: SYSTEM_EXTENSION_MANIFEST_SCHEMA.to_string(),
        extension_id: "molten.fixture.echo".to_string(),
        service_id: "molten.fixture.echo.service".to_string(),
        implementation_ref: HASH_A.to_string(),
        callback_groups: vec![
            "initialize".to_string(),
            "start".to_string(),
            "request".to_string(),
            "health".to_string(),
            "checkpoint".to_string(),
            "recover".to_string(),
            "drain".to_string(),
            "shutdown".to_string(),
        ],
        required_ports: vec![requirement()],
        optional_ports: Vec::new(),
        capability_refs: vec![HASH_B.to_string()],
        policy_refs: vec![HASH_C.to_string()],
        provenance_refs: vec![HASH_D.to_string()],
        resources: resources(),
        recovery_group: None,
        execution_profile: ExecutionProfile::SandboxedComponent,
        state_schema: "molten.fixture.echo.state.v1".to_string(),
        compatible_state_schemas: vec!["molten.fixture.echo.state.v1".to_string()],
        evidence_profile_ref: HASH_A.to_string(),
        initial_generation: INITIAL_SYSTEM_EXTENSION_GENERATION,
        non_claims: REQUIRED_SYSTEM_EXTENSION_NON_CLAIMS.to_vec(),
    }
}

fn admitted_manifest() -> AdmittedSystemExtensionManifest {
    let registry = crate::fabric::build_fabric_port_registry(&[descriptor()]).expect("valid fixture registry");
    let tier = tier_admission();
    admit_system_extension_manifest(&manifest_input(), SystemExtensionAdmissionContext {
        registry: &registry,
        tier_admission: &tier,
        admitted_execution_profiles: &[ExecutionProfile::SandboxedComponent],
    })
    .expect("valid fixture manifest")
}

fn transition(state: &LifecycleState, kind: LifecycleEventKind) -> LifecycleState {
    plan_lifecycle_transition(
        state,
        &LifecycleEvent::simple(kind, state.generation, state.incarnation),
        ResourceUsage::default(),
        resources().max_restart_attempts,
    )
    .expect("valid fixture transition")
}

fn running_state() -> LifecycleState {
    let installed = plan_lifecycle_transition(
        &LifecycleState::absent(),
        &LifecycleEvent::simple(LifecycleEventKind::Install, INITIAL_SYSTEM_EXTENSION_GENERATION, Incarnation::new(0)),
        ResourceUsage::default(),
        resources().max_restart_attempts,
    )
    .expect("install");
    let admitted = transition(&installed, LifecycleEventKind::Admit);
    let initializing = transition(&admitted, LifecycleEventKind::BeginInitialize);
    let initialized = transition(&initializing, LifecycleEventKind::InitializeSucceeded);
    let starting = transition(&initialized, LifecycleEventKind::BeginStart);
    transition(&starting, LifecycleEventKind::StartSucceeded)
}

fn request_event() -> CallbackEvent {
    CallbackEvent {
        callback: CallbackKind::Request,
        generation: INITIAL_SYSTEM_EXTENSION_GENERATION,
        incarnation: Incarnation::new(0),
        event_ref: HASH_B.to_string(),
        payload_ref: Some(HASH_C.to_string()),
        accounted_bytes: REQUEST_BYTES,
        logical_tick: REQUEST_LOGICAL_TICK,
        deadline_tick: Some(REQUEST_DEADLINE_TICK),
        cancellation_requested: false,
    }
}

// r[verify molten.system_extension.manifest]
#[test]
fn manifest_admission_binds_exact_ports_and_profile() {
    let admitted = admitted_manifest();

    assert_eq!(admitted.execution_profile, ExecutionProfile::SandboxedComponent);
    assert_eq!(admitted.required_port_bindings.len(), 1);
    assert_eq!(admitted.required_port_bindings[0].key, crate::fabric::FabricPortKey {
        port_id: PORT_ID.to_string(),
        version: PORT_VERSION.to_string(),
    });
    assert!(admitted.declares_callback(CallbackKind::Request));
}

// r[verify molten.system_extension.manifest]
#[test]
fn plugin_metadata_and_unadmitted_profiles_cannot_activate_as_system_extensions() {
    let registry = crate::fabric::build_fabric_port_registry(&[descriptor()]).expect("valid fixture registry");
    let mut input = manifest_input();
    input.schema = "molten.plugin.manifest.v1".to_string();
    input.execution_profile = ExecutionProfile::InProcessNative;
    let forged_plugin_admission = crate::fabric::ExtensionTierAdmission {
        tier: crate::fabric::ExtensionTier::SandboxedPlugin,
        admitted_authorities: vec![crate::fabric::FabricAuthority::Transport],
        supporting_evidence: crate::fabric::REQUIRED_SYSTEM_EXTENSION_EVIDENCE.to_vec(),
    };

    let issues = admit_system_extension_manifest(&input, SystemExtensionAdmissionContext {
        registry: &registry,
        tier_admission: &forged_plugin_admission,
        admitted_execution_profiles: &[ExecutionProfile::SandboxedComponent],
    })
    .expect_err("plugin metadata and fallback profile must deny");

    assert!(issues.iter().any(|issue| matches!(issue, ManifestIssue::SchemaMismatch { .. })));
    assert!(issues.contains(&ManifestIssue::WrongExtensionTier(crate::fabric::ExtensionTier::SandboxedPlugin)));
    assert!(issues.contains(&ManifestIssue::ExecutionProfileNotAdmitted(ExecutionProfile::InProcessNative)));
}

// r[verify molten.system_extension.manifest]
#[test]
fn manifest_rejects_unknown_callbacks_missing_lifecycle_and_missing_nonclaims() {
    let registry = crate::fabric::build_fabric_port_registry(&[descriptor()]).expect("valid fixture registry");
    let tier = tier_admission();
    let mut input = manifest_input();
    input.callback_groups.push("ambient-loop".to_string());
    input.callback_groups.retain(|callback| callback != "shutdown");
    input
        .non_claims
        .retain(|non_claim| *non_claim != SystemExtensionNonClaim::CallbackSuccessIsNotDurability);

    let issues = admit_system_extension_manifest(&input, SystemExtensionAdmissionContext {
        registry: &registry,
        tier_admission: &tier,
        admitted_execution_profiles: &[ExecutionProfile::SandboxedComponent],
    })
    .expect_err("unknown callback and incomplete authority boundary must deny");

    assert!(issues.contains(&ManifestIssue::UnknownCallback("ambient-loop".to_string())));
    assert!(issues.contains(&ManifestIssue::MissingLifecycleCallback(CallbackKind::Shutdown)));
    assert!(issues.contains(&ManifestIssue::MissingNonClaim(SystemExtensionNonClaim::CallbackSuccessIsNotDurability)));
}

// r[verify molten.system_extension.lifecycle]
#[test]
fn lifecycle_is_explicit_and_rejects_delayed_old_generation_work() {
    let running = running_state();
    assert_eq!(running.phase, LifecyclePhase::Running);
    assert_eq!(running.health, HealthState::Healthy);

    let upgrade = LifecycleEvent {
        kind: LifecycleEventKind::BeginUpgrade,
        generation: running.generation,
        incarnation: running.incarnation,
        next_generation: running.generation.checked_add(1),
        checkpoint_ref: None,
        failure_class: None,
    };
    let upgrading =
        plan_lifecycle_transition(&running, &upgrade, ResourceUsage::default(), resources().max_restart_attempts)
            .expect("sequential generation upgrade");
    assert_eq!(upgrading.generation, running.generation.checked_add(1).expect("generation increment"));

    let mut delayed = request_event();
    delayed.generation = running.generation;
    let issues = plan_callback_dispatch(&admitted_manifest(), &upgrading, ResourceUsage::default(), &delayed, 0)
        .expect_err("old generation callback must deny before invocation");
    assert!(issues.contains(&DispatchIssue::StaleGeneration {
        actual: running.generation.get(),
        active: upgrading.generation.get(),
    }));

    let mut exhausted = running;
    exhausted.generation = Generation::new(u64::MAX);
    let overflow = plan_lifecycle_transition(
        &exhausted,
        &LifecycleEvent {
            kind: LifecycleEventKind::BeginUpgrade,
            generation: Generation::new(u64::MAX),
            incarnation: exhausted.incarnation,
            next_generation: Some(Generation::new(0)),
            checkpoint_ref: None,
            failure_class: None,
        },
        ResourceUsage::default(),
        resources().max_restart_attempts,
    )
    .expect_err("generation overflow must deny replacement");
    assert!(overflow.contains(&LifecycleIssue::GenerationOverflow));
}
