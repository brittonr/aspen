use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

// r[verify molten.system_extension.callbacks]
#[test]
fn callback_cancellation_deadline_and_byte_pressure_deny_before_invocation() {
    let manifest = admitted_manifest();
    let state = running_state();
    let mut undeclared_manifest = manifest.clone();
    undeclared_manifest.callbacks.retain(|callback| *callback != CallbackKind::Request);
    let undeclared_issues =
        plan_callback_dispatch(&undeclared_manifest, &state, ResourceUsage::default(), &request_event(), 0)
            .expect_err("undeclared callback must deny");
    assert!(undeclared_issues.contains(&DispatchIssue::CallbackNotDeclared(CallbackKind::Request)));

    let mut cancelled = request_event();
    cancelled.cancellation_requested = true;
    let cancelled_issues = plan_callback_dispatch(&manifest, &state, ResourceUsage::default(), &cancelled, 0)
        .expect_err("cancelled callback must deny");
    assert!(cancelled_issues.contains(&DispatchIssue::CancellationRequested));

    let mut expired = request_event();
    expired.deadline_tick = Some(REQUEST_LOGICAL_TICK - 1);
    let expired_issues = plan_callback_dispatch(&manifest, &state, ResourceUsage::default(), &expired, 0)
        .expect_err("expired callback must deny");
    assert!(expired_issues.iter().any(|issue| matches!(issue, DispatchIssue::DeadlineExpired { .. })));

    let mut oversized = request_event();
    oversized.accounted_bytes = manifest.resources.max_inflight_bytes + 1;
    let pressure_issues = plan_callback_dispatch(&manifest, &state, ResourceUsage::default(), &oversized, 0)
        .expect_err("byte pressure must deny");
    assert!(pressure_issues.iter().any(|issue| matches!(
        issue,
        DispatchIssue::Resource(ResourceIssue::UsageExceedsEnvelope {
            field: "inflight-bytes",
            ..
        })
    )));
}

// r[verify molten.system_extension.callbacks]
// r[verify molten.system_extension.typed_effects]
#[test]
fn admitted_callback_produces_only_validated_typed_port_effects() {
    let manifest = admitted_manifest();
    let state = running_state();
    let plan = plan_callback_dispatch(&manifest, &state, ResourceUsage::default(), &request_event(), 0)
        .expect("request callback admitted");
    let invocation = plan.invocation.expect("scheduled callback has invocation");
    let effect = TypedEffectRequest {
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
    };
    let outcome = CallbackOutcome {
        output_refs: vec![HASH_A.to_string()],
        effects: vec![effect],
        state_ref: Some(HASH_B.to_string()),
        checkpoint_ref: None,
        health: HealthState::Healthy,
    };

    assert!(
        validate_callback_outcome(&manifest, state.generation, state.incarnation, &invocation, &outcome).is_empty()
    );
}

// r[verify molten.system_extension.typed_effects]
#[test]
fn ambient_and_unbound_effects_are_denied() {
    let manifest = admitted_manifest();
    let ambient = TypedEffectRequest {
        target: EffectTarget::Ambient(AmbientEffect::Filesystem),
        operation: OPERATION.to_string(),
        input_schema_ref: INPUT_SCHEMA.to_string(),
        output_schema_ref: OUTPUT_SCHEMA.to_string(),
        request_ref: HASH_A.to_string(),
        generation: INITIAL_SYSTEM_EXTENSION_GENERATION,
        incarnation: Incarnation::new(0),
        accounted_bytes: REQUEST_BYTES,
    };
    let mut unbound = ambient.clone();
    unbound.target = EffectTarget::FabricPort(crate::fabric::FabricPortKey {
        port_id: "molten.fabric.unbound".to_string(),
        version: PORT_VERSION.to_string(),
    });
    unbound.request_ref = HASH_B.to_string();

    let issues = validate_typed_effects(&manifest, INITIAL_SYSTEM_EXTENSION_GENERATION, Incarnation::new(0), &[
        ambient, unbound,
    ]);

    assert!(issues.contains(&EffectIssue::AmbientEffectDenied(AmbientEffect::Filesystem)));
    assert!(
        issues
            .iter()
            .any(|issue| matches!(issue, EffectIssue::PortNotBound(key) if key.port_id == "molten.fabric.unbound"))
    );
}

// r[verify molten.system_extension.backpressure]
#[test]
fn overload_policy_distinguishes_reject_delay_and_upstream_backpressure() {
    let usage = ResourceUsage {
        concurrent_callbacks: resources().max_concurrent_callbacks,
        ..ResourceUsage::default()
    };
    let mut envelope = resources();
    let rejected = plan_resource_admission(&envelope, usage, REQUEST_BYTES).expect("bounded rejection");
    assert_eq!(rejected.decision, AdmissionDecision::Reject);

    envelope.overload_policy = OverloadPolicy::Delay;
    let queued = plan_resource_admission(&envelope, usage, REQUEST_BYTES).expect("bounded queue");
    assert_eq!(queued.decision, AdmissionDecision::Queue);
    assert_eq!(queued.next_usage.queued_events, 1);

    envelope.overload_policy = OverloadPolicy::UpstreamBackpressure;
    let backpressured = plan_resource_admission(&envelope, usage, REQUEST_BYTES).expect("bounded backpressure");
    assert_eq!(backpressured.decision, AdmissionDecision::Backpressure);
    assert_eq!(backpressured.next_usage, usage);
}

// r[verify molten.system_extension.manifest]
#[test]
fn manifest_rejects_incompatible_required_port_without_version_fallback() {
    let registry = crate::fabric::build_fabric_port_registry(&[descriptor()]).expect("valid fixture registry");
    let tier = tier_admission();
    let mut input = manifest_input();
    input.required_ports[0].version = "v2".to_string();

    let issues = admit_system_extension_manifest(&input, SystemExtensionAdmissionContext {
        registry: &registry,
        tier_admission: &tier,
        admitted_execution_profiles: &[ExecutionProfile::SandboxedComponent],
    })
    .expect_err("incompatible required port must deny without fallback");

    assert!(issues.iter().any(|issue| matches!(
        issue,
        ManifestIssue::RequiredPortDenied { issues, .. }
            if issues.iter().any(|port_issue| matches!(
                port_issue,
                crate::fabric::FabricPortIssue::UnsupportedVersion { requested, .. } if requested == "v2"
            ))
    )));
}

// r[verify molten.system_extension.lifecycle]
#[test]
fn failed_checkpoint_and_recovery_take_explicit_failure_paths() {
    let running = running_state();
    let checkpointing = transition(&running, LifecycleEventKind::BeginCheckpoint);
    let checkpoint_failed = plan_lifecycle_transition(
        &checkpointing,
        &LifecycleEvent {
            kind: LifecycleEventKind::CheckpointFailed,
            generation: checkpointing.generation,
            incarnation: checkpointing.incarnation,
            next_generation: None,
            checkpoint_ref: None,
            failure_class: Some(FailureClass::Retryable),
        },
        ResourceUsage::default(),
        resources().max_restart_attempts,
    )
    .expect("retryable checkpoint failure is explicit");
    assert_eq!(checkpoint_failed.phase, LifecyclePhase::Failed);

    let recovering = transition(&checkpoint_failed, LifecycleEventKind::BeginRecovery);
    let recovery_failed = plan_lifecycle_transition(
        &recovering,
        &LifecycleEvent {
            kind: LifecycleEventKind::RecoveryFailed,
            generation: recovering.generation,
            incarnation: recovering.incarnation,
            next_generation: None,
            checkpoint_ref: None,
            failure_class: Some(FailureClass::Fatal),
        },
        ResourceUsage::default(),
        resources().max_restart_attempts,
    )
    .expect("fatal recovery failure is explicit");
    assert_eq!(recovery_failed.phase, LifecyclePhase::Quarantined);

    let illegal = plan_lifecycle_transition(
        &LifecycleState::absent(),
        &LifecycleEvent::simple(LifecycleEventKind::BeginStart, Generation::new(0), Incarnation::new(0)),
        ResourceUsage::default(),
        resources().max_restart_attempts,
    )
    .expect_err("illegal transition must deny");
    assert!(illegal.contains(&LifecycleIssue::IllegalTransition {
        phase: LifecyclePhase::Absent,
        event: LifecycleEventKind::BeginStart,
    }));
}

// r[verify molten.system_extension.lifecycle]
#[test]
fn drain_completion_rejects_live_resources() {
    let running = running_state();
    let draining = transition(&running, LifecycleEventKind::BeginDrain);
    let usage = ResourceUsage {
        concurrent_callbacks: 1,
        ..ResourceUsage::default()
    };
    let issues = plan_lifecycle_transition(
        &draining,
        &LifecycleEvent::simple(LifecycleEventKind::DrainSucceeded, draining.generation, draining.incarnation),
        usage,
        resources().max_restart_attempts,
    )
    .expect_err("drain with live callback must deny");
    assert!(issues.contains(&LifecycleIssue::ResourcesNotDrained(usage)));
}

// r[verify molten.system_extension.supervision]
#[test]
fn retry_budget_is_bounded_and_fatal_failures_quarantine() {
    assert_eq!(
        plan_supervision(FailureClass::Retryable, RestartBudget {
            restart_attempts: 0,
            max_restart_attempts: 1,
        }),
        SupervisionDecision::Restart
    );
    assert_eq!(
        plan_supervision(FailureClass::Retryable, RestartBudget {
            restart_attempts: 1,
            max_restart_attempts: 1,
        }),
        SupervisionDecision::Quarantine
    );
    assert_eq!(
        plan_supervision(FailureClass::Fatal, RestartBudget {
            restart_attempts: 0,
            max_restart_attempts: 1,
        }),
        SupervisionDecision::Quarantine
    );

    let running = running_state();
    let event = LifecycleEvent {
        kind: LifecycleEventKind::Failure,
        generation: running.generation,
        incarnation: running.incarnation,
        next_generation: None,
        checkpoint_ref: None,
        failure_class: Some(FailureClass::Fatal),
    };
    let failed =
        plan_lifecycle_transition(&running, &event, ResourceUsage::default(), resources().max_restart_attempts)
            .expect("fatal failure has explicit quarantine transition");
    assert_eq!(failed.phase, LifecyclePhase::Quarantined);
}
