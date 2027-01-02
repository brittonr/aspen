// Restart-fencing conformance trace and durable readmission fixtures.
//
// The trace installs and starts instance A, creates runtime-local work
// addressed to A, restarts the instance as B without changing the
// implementation generation, and then delivers every delayed item. The
// verdict names each delivery that the replacement instance would accept.
//
// r[verify molten.system_extension.incarnation_fencing]
// r[verify molten.system_extension.durable_readmission]
use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

mod replays;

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
        max_concurrent_callbacks: 4,
        max_queued_events: 4,
        max_inflight_bytes: MAX_INFLIGHT_BYTES_FIXTURE,
        max_open_streams: 1,
        max_timers: 4,
        max_effect_requests: 2,
        callback_deadline_ticks: CALLBACK_DEADLINE_TICKS,
        shutdown_grace_ticks: 20,
        max_restart_attempts: 2,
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

fn admitted_manifest() -> AdmittedSystemExtensionManifest {
    let registry = crate::fabric::build_fabric_port_registry(&[descriptor()]).expect("valid fixture registry");
    let tier = tier_admission();
    debug_assert!(!registry.descriptors().is_empty());
    debug_assert_eq!(tier.tier, crate::fabric::ExtensionTier::SystemExtension);
    admit_system_extension_manifest(
        &SystemExtensionManifestInput {
            schema: SYSTEM_EXTENSION_MANIFEST_SCHEMA.to_string(),
            extension_id: "molten.fixture.echo".to_string(),
            service_id: "molten.fixture.echo.service".to_string(),
            implementation_ref: HASH_A.to_string(),
            callback_groups: vec![
                "initialize".to_string(),
                "start".to_string(),
                "request".to_string(),
                "message".to_string(),
                "timer".to_string(),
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
        },
        SystemExtensionAdmissionContext {
            registry: &registry,
            tier_admission: &tier,
            admitted_execution_profiles: &[ExecutionProfile::SandboxedComponent],
        },
    )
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

fn failure_event(state: &LifecycleState) -> LifecycleEvent {
    LifecycleEvent {
        kind: LifecycleEventKind::Failure,
        generation: state.generation,
        incarnation: state.incarnation,
        next_generation: None,
        checkpoint_ref: None,
        failure_class: Some(FailureClass::Retryable),
    }
}

fn running_instance() -> LifecycleState {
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

fn restarted_instance(state: &LifecycleState) -> LifecycleState {
    let failed = plan_lifecycle_transition(
        state,
        &failure_event(state),
        ResourceUsage::default(),
        resources().max_restart_attempts,
    )
    .expect("instance failure");
    let restarting = transition(&failed, LifecycleEventKind::BeginRestart);
    let starting = transition(&restarting, LifecycleEventKind::BeginStart);
    transition(&starting, LifecycleEventKind::StartSucceeded)
}

fn timer_event(state: &LifecycleState) -> CallbackEvent {
    CallbackEvent {
        callback: CallbackKind::Timer,
        generation: state.generation,
        incarnation: state.incarnation,
        event_ref: HASH_B.to_string(),
        payload_ref: None,
        accounted_bytes: REQUEST_BYTES,
        logical_tick: REQUEST_LOGICAL_TICK,
        deadline_tick: Some(REQUEST_DEADLINE_TICK),
        cancellation_requested: false,
    }
}

fn request_event(state: &LifecycleState) -> CallbackEvent {
    CallbackEvent {
        callback: CallbackKind::Request,
        generation: state.generation,
        incarnation: state.incarnation,
        event_ref: HASH_B.to_string(),
        payload_ref: Some(HASH_C.to_string()),
        accounted_bytes: REQUEST_BYTES,
        logical_tick: REQUEST_LOGICAL_TICK,
        deadline_tick: Some(REQUEST_DEADLINE_TICK),
        cancellation_requested: false,
    }
}

fn effect(state: &LifecycleState) -> TypedEffectRequest {
    TypedEffectRequest {
        target: EffectTarget::FabricPort(crate::fabric::FabricPortKey {
            port_id: PORT_ID.to_string(),
            version: PORT_VERSION.to_string(),
        }),
        operation: OPERATION.to_string(),
        input_schema_ref: INPUT_SCHEMA.to_string(),
        output_schema_ref: OUTPUT_SCHEMA.to_string(),
        request_ref: HASH_D.to_string(),
        generation: state.generation,
        incarnation: state.incarnation,
        accounted_bytes: REQUEST_BYTES,
    }
}
