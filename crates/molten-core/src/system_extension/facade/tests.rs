use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

mod sequencing;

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
const STATE_SCHEMA: &str = "molten.fixture.facade.state.v1";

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

fn extension_manifest() -> crate::system_extension::AdmittedSystemExtensionManifest {
    let registry = crate::fabric::build_fabric_port_registry(&[descriptor()]).expect("valid fixture registry");
    let tier: crate::fabric::ExtensionTierAdmission =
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
        .expect("valid tier admission");
    debug_assert!(!registry.descriptors().is_empty());
    debug_assert_eq!(tier.tier, crate::fabric::ExtensionTier::SystemExtension);
    crate::system_extension::admit_system_extension_manifest(
        &crate::system_extension::SystemExtensionManifestInput {
            schema: crate::system_extension::SYSTEM_EXTENSION_MANIFEST_SCHEMA.to_string(),
            extension_id: "molten.fixture.facade".to_string(),
            service_id: "molten.fixture.facade.service".to_string(),
            implementation_ref: HASH_A.to_string(),
            callback_groups: vec![
                "initialize".to_string(),
                "start".to_string(),
                "request".to_string(),
                "timer".to_string(),
                "drain".to_string(),
                "shutdown".to_string(),
            ],
            required_ports: vec![requirement()],
            optional_ports: Vec::new(),
            capability_refs: vec![HASH_B.to_string()],
            policy_refs: vec![HASH_C.to_string()],
            provenance_refs: vec![HASH_D.to_string()],
            resources: crate::system_extension::ResourceEnvelope {
                max_concurrent_callbacks: 2,
                max_queued_events: 2,
                max_inflight_bytes: 4_096,
                max_open_streams: 1,
                max_timers: 2,
                max_effect_requests: 2,
                callback_deadline_ticks: 16,
                shutdown_grace_ticks: 32,
                max_restart_attempts: 2,
                overload_policy: crate::system_extension::OverloadPolicy::Reject,
            },
            recovery_group: None,
            execution_profile: crate::system_extension::ExecutionProfile::SandboxedComponent,
            state_schema: STATE_SCHEMA.to_string(),
            compatible_state_schemas: vec![STATE_SCHEMA.to_string()],
            evidence_profile_ref: HASH_A.to_string(),
            initial_generation: crate::system_extension::INITIAL_SYSTEM_EXTENSION_GENERATION,
            non_claims: crate::system_extension::REQUIRED_SYSTEM_EXTENSION_NON_CLAIMS.to_vec(),
        },
        crate::system_extension::SystemExtensionAdmissionContext {
            registry: &registry,
            tier_admission: &tier,
            admitted_execution_profiles: &[crate::system_extension::ExecutionProfile::SandboxedComponent],
        },
    )
    .expect("valid fixture manifest")
}

fn phase(phase: &str, legal: &[&str], postponable: &[&str]) -> FacadePhaseEntry {
    FacadePhaseEntry {
        phase: phase.to_string(),
        legal_events: legal.iter().map(|event| (*event).to_string()).collect(),
        postponable_events: postponable.iter().map(|event| (*event).to_string()).collect(),
        postponement_bound: if postponable.is_empty() { None } else { Some(2) },
        state_timeout_ticks: None,
        timeout_fencing: None,
    }
}

fn facade_input(profile: FacadeProfile) -> FacadeManifestInput {
    FacadeManifestInput {
        schema: FACADE_MANIFEST_SCHEMA.to_string(),
        extension_manifest_ref: HASH_A.to_string(),
        service_id: "molten.fixture.facade.service".to_string(),
        profile,
        event_schema_ref: HASH_B.to_string(),
        state_schema_ref: HASH_C.to_string(),
        reply_schema_ref: HASH_D.to_string(),
        completion_schema_ref: (profile == FacadeProfile::Task).then(|| HASH_A.to_string()),
        phase_table: Vec::new(),
        max_concurrency: 2,
    }
}

fn admitted_facade(profile: FacadeProfile) -> AdmittedFacadeManifest {
    let mut input = facade_input(profile);
    if profile == FacadeProfile::StateMachine {
        input.phase_table = vec![phase("idle", &["command"], &[])];
    }
    admit_facade_manifest(&input).expect("admitted facade manifest")
}

fn admitted_state_machine() -> AdmittedFacadeManifest {
    let mut input = facade_input(FacadeProfile::StateMachine);
    let mut idle = phase("idle", &["start"], &["configure"]);
    idle.state_timeout_ticks = Some(30);
    idle.timeout_fencing = Some(TimeoutFencing::IncarnationAndPhase);
    let running = phase("running", &["command"], &["configure"]);
    input.phase_table = vec![idle, running];
    admit_facade_manifest(&input).expect("admitted state machine facade")
}

fn runtime_state(phase: &str) -> FacadeRuntimeState {
    FacadeRuntimeState {
        generation: crate::system_extension::INITIAL_SYSTEM_EXTENSION_GENERATION,
        incarnation: crate::system_extension::Incarnation::new(0),
        phase: phase.to_string(),
        state_ref: Some(HASH_C.to_string()),
        turn_sequence: 1,
        postponed: Vec::new(),
        completed: false,
    }
}

fn event(kind: &str, sequence: u64) -> FacadeEvent {
    FacadeEvent {
        kind: kind.to_string(),
        payload_ref: Some(HASH_B.to_string()),
        logical_tick: 10,
        expected_turn_sequence: sequence,
    }
}

#[test]
fn each_profile_admits_a_minimal_manifest() {
    for profile in [FacadeProfile::Service, FacadeProfile::StateMachine, FacadeProfile::Task] {
        let admitted = admitted_facade(profile);
        assert_eq!(admitted.profile, profile);
        assert_eq!(admitted.max_concurrency, 2);
    }
    let state_machine = admitted_state_machine();
    assert_eq!(state_machine.phase_table.len(), 2);
}

#[test]
fn admission_rejects_illegal_tables_unbounded_postponement_and_unfenced_timers() {
    let mut input = facade_input(FacadeProfile::StateMachine);
    let mut unbounded_phase = phase("idle", &[], &["configure"]);
    unbounded_phase.postponement_bound = None;
    input.phase_table = vec![unbounded_phase];
    let unbounded = admit_facade_manifest(&input).expect_err("unbounded postponement must deny");
    assert!(unbounded.contains(&FacadeAdmissionIssue::UnboundedPostponement {
        phase: "idle".to_string()
    }));

    let mut input = facade_input(FacadeProfile::StateMachine);
    let mut unfenced = phase("idle", &[], &[]);
    unfenced.state_timeout_ticks = Some(30);
    input.phase_table = vec![unfenced];
    let issues = admit_facade_manifest(&input).expect_err("an unfenced state timeout must deny");
    assert!(issues.contains(&FacadeAdmissionIssue::UnfencedStateTimeout {
        phase: "idle".to_string()
    }));

    let mut input = facade_input(FacadeProfile::Service);
    input.phase_table = vec![phase("idle", &["start"], &[])];
    let issues = admit_facade_manifest(&input).expect_err("a service profile must not carry a phase table");
    assert!(issues.contains(&FacadeAdmissionIssue::UnexpectedPhaseTable));

    let mut input = facade_input(FacadeProfile::Task);
    input.completion_schema_ref = None;
    let issues = admit_facade_manifest(&input).expect_err("a task profile needs a completion schema");
    assert!(issues.contains(&FacadeAdmissionIssue::MissingTaskCompletionSchema));

    let mut input = facade_input(FacadeProfile::Service);
    input.max_concurrency = 0;
    let issues = admit_facade_manifest(&input).expect_err("a concurrency limit below one must deny");
    assert!(issues.contains(&FacadeAdmissionIssue::ConcurrencyLimitBelowOne));
}

#[test]
fn illegal_event_for_phase_is_rejected_and_the_state_does_not_change() {
    let facade = admitted_state_machine();
    let state = runtime_state("running");
    let issues = admit_facade_event(&facade, &state, &event("unknown", state.turn_sequence))
        .expect_err("an event outside the phase table must deny");
    assert!(issues.contains(&FacadeTurnIssue::IllegalEventForPhase {
        phase: "running".to_string(),
        event: "unknown".to_string(),
    }));
    assert_eq!(state.phase, "running");
    assert_eq!(state.turn_sequence, 1);
}

#[test]
fn stale_state_timer_cannot_transition_a_replacement() {
    let facade = admitted_state_machine();
    let state = runtime_state("idle");
    let earlier_phase = FacadeTimerDelivery {
        timer_ref: "timer-early-phase".to_string(),
        phase: "running".to_string(),
        incarnation: state.incarnation,
        logical_tick: 10,
    };
    let issues = admit_facade_timer(&facade, &state, &earlier_phase).expect_err("a timer from another phase must deny");
    assert!(issues.contains(&FacadeTurnIssue::StaleTimer {
        timer_ref: "timer-early-phase".to_string(),
        phase: "running".to_string(),
        incarnation: state.incarnation,
    }));

    let replacement = FacadeRuntimeState {
        incarnation: crate::system_extension::Incarnation::new(1),
        ..state.clone()
    };
    let earlier_incarnation = FacadeTimerDelivery {
        timer_ref: "timer-early-incarnation".to_string(),
        phase: "idle".to_string(),
        incarnation: crate::system_extension::Incarnation::new(0),
        logical_tick: 10,
    };
    let issues = admit_facade_timer(&facade, &replacement, &earlier_incarnation)
        .expect_err("a timer from an earlier incarnation must deny");
    assert!(issues.contains(&FacadeTurnIssue::StaleTimer {
        timer_ref: "timer-early-incarnation".to_string(),
        phase: "idle".to_string(),
        incarnation: crate::system_extension::Incarnation::new(0),
    }));

    let current = FacadeTimerDelivery {
        timer_ref: "timer-current".to_string(),
        phase: "idle".to_string(),
        incarnation: state.incarnation,
        logical_tick: 10,
    };
    admit_facade_timer(&facade, &state, &current).expect("a current timer is admitted");
}
