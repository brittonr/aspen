// r[impl molten.system_extension.native_host.validation]
use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

mod value;

const HASH_A: &str = "blake3:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const HASH_B: &str = "blake3:bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
const HASH_C: &str = "blake3:cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc";
const HASH_D: &str = "blake3:dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd";
const HASH_E: &str = "blake3:eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee";
const HASH_F: &str = "blake3:ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff";
const GENERATION: u64 = 1;
const STALE_GENERATION: u64 = 2;
const CALLBACK_PAYLOAD: &[u8] = b"native-core-ingress-v2";
const MAX_CALLBACK_BYTES: u64 = 4_096;
const MAX_DIAGNOSTIC_BYTES: u64 = 1_024;
const MAX_INSTANCES: usize = 4;
const MAX_OPERATIONS: usize = 8;
const MAX_BINDINGS: usize = 8;
const MAX_POLICIES: usize = 4;

fn profile() -> GuestDaemonProfile {
    GuestDaemonProfile {
        schema: NATIVE_HOST_PROFILE_SCHEMA.to_string(),
        profile_id: "native-host-local-pilot-v2".to_string(),
        profile_ref: HASH_A.to_string(),
        execution_profile_ref: HASH_B.to_string(),
        transport_profile_ref: HASH_C.to_string(),
        alpn: NATIVE_ALPN.to_string(),
        framing: NATIVE_FRAMING.to_string(),
        max_callback_input_bytes: MAX_CALLBACK_BYTES,
        max_callback_output_bytes: MAX_CALLBACK_BYTES,
        max_diagnostic_bytes: MAX_DIAGNOSTIC_BYTES,
        max_materialized_value_bytes: MAX_CALLBACK_BYTES,
        max_instances: MAX_INSTANCES,
        max_unresolved_operations: MAX_OPERATIONS,
        max_port_bindings: MAX_BINDINGS,
        max_policy_refs: MAX_POLICIES,
        max_materialized_values: MAX_OPERATIONS,
        is_local_live_pilot: true,
        requires_materialized_values: true,
        non_claims: REQUIRED_NATIVE_HOST_NON_CLAIMS.to_vec(),
    }
}

fn executable() -> GuestExecutableEvidence {
    GuestExecutableEvidence {
        schema: NATIVE_EXECUTABLE_EVIDENCE_SCHEMA.to_string(),
        executable_ref: HASH_A.to_string(),
        executable_bytes_ref: HASH_B.to_string(),
        artifact_kind_ref: HASH_C.to_string(),
        target_ref: HASH_D.to_string(),
        dependency_closure_ref: HASH_E.to_string(),
        materialization_ref: HASH_F.to_string(),
        provenance_ref: HASH_A.to_string(),
        source_gate_ref: HASH_B.to_string(),
        policy_ref: HASH_C.to_string(),
        authority_ref: HASH_D.to_string(),
        resource_ref: HASH_E.to_string(),
        execution_profile_ref: HASH_B.to_string(),
        manifest_ref: HASH_F.to_string(),
        state_schema_ref: HASH_A.to_string(),
        port_binding_refs: vec![HASH_B.to_string()],
    }
}

fn instance() -> GuestInstanceRecord {
    GuestInstanceRecord {
        schema: NATIVE_INSTANCE_STATE_SCHEMA.to_string(),
        instance_id: "fixture-instance".to_string(),
        extension_id: "fixture-extension".to_string(),
        service_id: "fixture-service".to_string(),
        manifest_ref: HASH_F.to_string(),
        executable_ref: HASH_A.to_string(),
        profile_ref: HASH_A.to_string(),
        state_schema_ref: HASH_A.to_string(),
        lifecycle: super::super::LifecycleState {
            generation: super::super::Generation::new(GENERATION),
            incarnation: super::super::Incarnation::new(0),
            phase: super::super::LifecyclePhase::Running,
            restart_attempts: 0,
            health: super::super::HealthState::Healthy,
            checkpoint_ref: Some(HASH_B.to_string()),
        },
        usage: super::super::ResourceUsage::default(),
        callback_sequence: 0,
        event_sequence: 0,
        state_ref: Some(HASH_C.to_string()),
        checkpoint_ref: Some(HASH_B.to_string()),
        unresolved: Vec::new(),
        completed_operations: Vec::new(),
        completed_operation_refs: Vec::new(),
        evidence_refs: vec![HASH_C.to_string()],
        is_accepting_ingress: true,
    }
}

fn operation(kind: GuestOperationKind) -> GuestOperationRecord {
    GuestOperationRecord {
        schema: NATIVE_OPERATION_SCHEMA.to_string(),
        operation_ref: HASH_D.to_string(),
        parent_ref: HASH_E.to_string(),
        kind,
        generation: super::super::Generation::new(GENERATION),
        state: GuestOperationState::IntentCommitted,
        terminal_ref: None,
        is_retry_permitted: false,
    }
}

fn ingress() -> GuestIngressEnvelope {
    let payload = CALLBACK_PAYLOAD.to_vec();
    let payload_ref = format!("blake3:{}", blake3::hash(&payload).to_hex());
    let accounted_bytes = u64::try_from(payload.len()).expect("core ingress payload length");
    debug_assert!(!payload.is_empty());
    debug_assert!(payload_ref.starts_with("blake3:"));
    GuestIngressEnvelope {
        schema: NATIVE_INGRESS_SCHEMA.to_string(),
        request_ref: HASH_A.to_string(),
        endpoint_ref: HASH_B.to_string(),
        peer_ref: HASH_C.to_string(),
        service_id: "fixture-service".to_string(),
        manifest_ref: HASH_F.to_string(),
        generation: super::super::Generation::new(GENERATION),
        authority_ref: HASH_D.to_string(),
        policy_ref: HASH_E.to_string(),
        resource_ref: HASH_F.to_string(),
        transport_profile_ref: HASH_C.to_string(),
        alpn: NATIVE_ALPN.to_string(),
        framing: NATIVE_FRAMING.to_string(),
        payload: GuestCallbackValue {
            value_ref: payload_ref,
            bytes: payload,
        },
        accounted_bytes,
    }
}

// r[verify molten.system_extension.native_host.callback_protocol]
// r[verify molten.system_extension.native_host.execution]
// r[verify molten.system_extension.native_host.durability]
// r[verify molten.system_extension.native_host.effects]
// r[verify molten.system_extension.native_host.neutrality]
// r[verify molten.system_extension.native_host.validation]
#[test]
fn contract_surface_binds_protocol_execution_state_effects_and_neutral_identity() {
    assert_eq!(NATIVE_CALLBACK_ENVELOPE_SCHEMA, "molten.system-extension.native-callback-envelope.v3");
    assert_eq!(NATIVE_FRAMING, "preserves-packed-materialized-values-v2");
    assert_eq!(NATIVE_INSTANCE_STATE_SCHEMA, "molten.system-extension.native-instance-state.v3");
    assert_eq!(GuestOperationKind::Effect.as_str(), "effect");
    assert!(!NATIVE_HOST_PROFILE_SCHEMA.contains("kiln"));
}

// r[verify molten.system_extension.native_host.executable]
#[test]
fn complete_executable_evidence_passes_and_possession_alone_denies() {
    let profile = admit_guest_daemon_profile(&profile()).expect("native host profile");
    let admitted = admit_guest_executable(&profile, &executable()).expect("native executable");
    assert_eq!(admitted.executable.execution_profile_ref, HASH_B);

    let mut possession = executable();
    possession.provenance_ref.clear();
    possession.policy_ref.clear();
    possession.authority_ref.clear();
    let issues = admit_guest_executable(&profile, &possession).expect_err("possession alone must deny");
    assert!(issues.len() >= 3);
}

// r[verify molten.system_extension.native_host.intent]
// r[verify molten.system_extension.native_host.recovery]
#[test]
fn intent_precedes_start_and_unknown_never_enables_retry() {
    let profile = admit_guest_daemon_profile(&profile()).expect("native host profile");
    let with_intent = commit_guest_operation_intent(&profile, &instance(), operation(GuestOperationKind::Callback))
        .expect("callback intent");
    let started =
        observe_guest_operation(&with_intent, HASH_D, GuestOperationState::Started, None).expect("start observation");
    let unknown =
        observe_guest_operation(&started, HASH_D, GuestOperationState::Unknown, None).expect("unknown observation");
    let inventory = classify_guest_restore(&unknown);
    assert_eq!(inventory[0].class, GuestRestoreClass::Unknown);
    assert!(!inventory[0].is_retry_permitted);
    assert!(commit_guest_operation_intent(&profile, &unknown, operation(GuestOperationKind::Callback)).is_err());
}

// r[verify molten.system_extension.native_host.effect_completion]
#[test]
fn linked_effect_completion_passes_and_stale_or_duplicate_completion_denies() {
    let profile = admit_guest_daemon_profile(&profile()).expect("native host profile");
    let pending = commit_guest_operation_intent(&profile, &instance(), operation(GuestOperationKind::Effect))
        .expect("effect intent");
    let input = GuestEffectCompletionInput {
        completion_ref: HASH_C.to_string(),
        effect_ref: HASH_E.to_string(),
        operation_ref: HASH_D.to_string(),
        port_binding_ref: HASH_B.to_string(),
        generation: super::super::Generation::new(GENERATION),
    };
    let plan = admit_guest_effect_completion(&pending, &input).expect("linked completion");
    assert_eq!(plan.payload_ref, HASH_C);

    let mut stale = input.clone();
    stale.generation = super::super::Generation::new(STALE_GENERATION);
    assert!(admit_guest_effect_completion(&pending, &stale).is_err());
    let terminal = observe_guest_operation(&pending, HASH_D, GuestOperationState::Terminal, Some(HASH_C.to_string()))
        .expect("terminal effect");
    assert!(admit_guest_effect_completion(&terminal, &input).is_ok());
    let consumed = consume_guest_effect_completion(&terminal, &input).expect("consume completion");
    assert!(admit_guest_effect_completion(&consumed, &input).is_err());
}

// r[verify molten.system_extension.native_host.recovery]
#[test]
fn startup_inventory_classifies_every_unresolved_operation_state_without_retry() {
    let mut candidate = instance();
    candidate.unresolved = [
        ("not-started", GuestOperationState::IntentCommitted, GENERATION),
        ("running", GuestOperationState::Started, GENERATION),
        ("terminal", GuestOperationState::Terminal, GENERATION),
        ("unknown", GuestOperationState::Unknown, GENERATION),
        ("stale", GuestOperationState::Started, STALE_GENERATION),
    ]
    .into_iter()
    .map(|(label, state, generation)| GuestOperationRecord {
        schema: NATIVE_OPERATION_SCHEMA.to_string(),
        operation_ref: guest_identity_ref(&[label]),
        parent_ref: HASH_E.to_string(),
        kind: GuestOperationKind::Callback,
        generation: super::super::Generation::new(generation),
        state,
        terminal_ref: (state == GuestOperationState::Terminal).then(|| HASH_C.to_string()),
        is_retry_permitted: false,
    })
    .collect();
    let classes = classify_guest_restore(&candidate)
        .into_iter()
        .map(|row| (row.class, row.is_retry_permitted))
        .collect::<Vec<_>>();
    assert!(classes.contains(&(GuestRestoreClass::NotStarted, false)));
    assert!(classes.contains(&(GuestRestoreClass::RunningObserved, false)));
    assert!(classes.contains(&(GuestRestoreClass::Terminal, false)));
    assert!(classes.contains(&(GuestRestoreClass::Unknown, false)));
    assert!(classes.contains(&(GuestRestoreClass::Stale, false)));
}

#[test]
fn recovery_admission_rejects_profile_checkpoint_and_state_schema_drift() {
    let profile = admit_guest_daemon_profile(&profile()).expect("native host profile");
    let executable = admit_guest_executable(&profile, &executable()).expect("native executable");
    let mut invalid = instance();
    invalid.profile_ref = HASH_F.to_string();
    invalid.state_schema_ref = HASH_F.to_string();
    invalid.checkpoint_ref = None;
    let issues =
        admit_guest_instance_restore(&profile, &executable, &invalid).expect_err("incompatible recovery must deny");
    assert!(issues.len() >= 3);
}

// r[verify molten.system_extension.native_host.operator]
#[test]
fn removal_requires_terminal_idle_instance_without_unresolved_work() {
    let profile = admit_guest_daemon_profile(&profile()).expect("native host profile");
    let pending = commit_guest_operation_intent(&profile, &instance(), operation(GuestOperationKind::Effect))
        .expect("effect intent");
    assert!(admit_guest_removal(&pending).is_err());

    let mut removable = instance();
    removable.lifecycle.phase = super::super::LifecyclePhase::Stopped;
    removable.is_accepting_ingress = false;
    let plan = admit_guest_removal(&removable).expect("removal admission");
    assert_eq!(plan.instance_id, "fixture-instance");
}
