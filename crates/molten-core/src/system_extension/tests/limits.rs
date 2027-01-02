use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

// r[verify molten.system_extension.final_validation]
#[test]
fn executable_conformance_requires_observed_invocations_not_receipts_alone() {
    let callbacks = vec![CallbackKind::Initialize, CallbackKind::Start, CallbackKind::Request];
    let positive = ExecutableConformanceInput {
        execution_profile: ExecutionProfile::SandboxedComponent,
        required_callbacks: callbacks.clone(),
        observations: callbacks
            .iter()
            .map(|callback| CallbackObservation {
                callback: *callback,
                invocation_count: 1,
            })
            .collect(),
        execution_binding_refs: vec![HASH_A.to_string()],
    };
    assert!(validate_executable_conformance(&positive).is_empty());

    let receipt_only = ExecutableConformanceInput {
        execution_profile: ExecutionProfile::SandboxedComponent,
        required_callbacks: callbacks,
        observations: Vec::new(),
        execution_binding_refs: vec![HASH_B.to_string()],
    };
    let issues = validate_executable_conformance(&receipt_only);
    assert!(issues.contains(&ExecutableConformanceIssue::MissingInvocation(CallbackKind::Initialize)));
    assert!(issues.contains(&ExecutableConformanceIssue::MissingInvocation(CallbackKind::Start)));
    assert!(issues.contains(&ExecutableConformanceIssue::MissingInvocation(CallbackKind::Request)));
}

// r[verify molten.system_extension.lifecycle]
#[test]
fn state_migration_requires_explicit_compatible_source_and_current_target() {
    let manifest = admitted_manifest();
    let plan = plan_state_migration(&manifest, MigrationSchemaPair {
        source_schema: &manifest.state_schema,
        target_schema: &manifest.state_schema,
    })
    .expect("self-compatible state migration");
    assert_eq!(plan.source_schema, manifest.state_schema);
    assert_eq!(plan.target_schema, manifest.state_schema);

    let issues = plan_state_migration(&manifest, MigrationSchemaPair {
        source_schema: "molten.fixture.echo.state.v0",
        target_schema: "molten.fixture.echo.state.v2",
    })
    .expect_err("unknown source and wrong target must deny");
    assert!(
        issues.contains(&StateMigrationIssue::SourceSchemaNotCompatible("molten.fixture.echo.state.v0".to_string()))
    );
    assert!(issues.contains(&StateMigrationIssue::TargetSchemaMismatch {
        actual: "molten.fixture.echo.state.v2".to_string(),
        expected: manifest.state_schema,
    }));
}

// r[verify molten.system_extension.backpressure]
#[test]
fn stream_and_timer_counters_are_bounded_and_fail_closed_on_underflow() {
    let envelope = resources();
    let stream = reserve_stream(&envelope, ResourceUsage::default()).expect("first stream admitted");
    assert_eq!(stream.open_streams, 1);
    assert!(reserve_stream(&envelope, stream).is_err());
    assert_eq!(release_stream(stream).expect("stream release").open_streams, 0);
    assert!(release_stream(ResourceUsage::default()).is_err());

    let timer = reserve_timer(&envelope, ResourceUsage::default()).expect("first timer admitted");
    assert_eq!(timer.timers, 1);
    assert!(reserve_timer(&envelope, timer).is_err());
    assert_eq!(release_timer(timer).expect("timer release").timers, 0);
    assert!(release_timer(ResourceUsage::default()).is_err());
}

#[test]
fn fabric_non_claims_remain_distinct_from_extension_non_claims() {
    assert!(
        crate::fabric::REQUIRED_FABRIC_NON_CLAIMS
            .contains(&crate::fabric::FabricNonClaim::ExtensionSemanticCorrectness)
    );
    assert!(
        REQUIRED_SYSTEM_EXTENSION_NON_CLAIMS
            .contains(&SystemExtensionNonClaim::CallbackSuccessIsNotSemanticCorrectness)
    );
}

// r[verify molten.system_extension.recovery_groups]
#[test]
fn recovery_group_manifest_accepts_valid_and_rejects_invalid_declarations() {
    let registry = crate::fabric::build_fabric_port_registry(&[descriptor()]).expect("valid fixture registry");
    let tier = tier_admission();
    let context = SystemExtensionAdmissionContext {
        registry: &registry,
        tier_admission: &tier,
        admitted_execution_profiles: &[ExecutionProfile::SandboxedComponent],
    };
    let member = |member_id: &str, restart_class, after: &[&str]| RecoveryGroupMember {
        member_id: member_id.to_string(),
        restart_class,
        after: after.iter().map(|value| (*value).to_string()).collect(),
    };
    let valid_group = RecoveryGroupDeclaration {
        group_id: "group-main".to_string(),
        members: vec![
            member("primary", RestartClass::Permanent, &[]),
            member("worker", RestartClass::Transient, &["primary"]),
        ],
        window_ticks: 100,
        backoff_ticks: 5,
        max_restarts_per_member: 3,
        max_restarts_per_group: 6,
        elapsed_source_ref: "blake3:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".to_string(),
    };
    let mut input = manifest_input();
    input.recovery_group = Some(valid_group.clone());
    let admitted = admit_system_extension_manifest(&input, context).expect("valid recovery group admitted");
    assert_eq!(admitted.recovery_group, Some(valid_group.clone()));

    input.recovery_group = Some(RecoveryGroupDeclaration {
        members: vec![
            member("primary", RestartClass::Permanent, &[]),
            member("primary", RestartClass::Transient, &[]),
        ],
        ..valid_group
    });
    let issues = admit_system_extension_manifest(&input, context).expect_err("duplicate member denied");
    assert!(issues.iter().any(|issue| matches!(
        issue,
        ManifestIssue::RecoveryGroup(RecoveryGroupIssue::DuplicateMember(value)) if value == "primary"
    )));
}

// r[verify molten.system_extension.lifecycle]
#[test]
fn generation_and_incarnation_boundaries_are_explicit() {
    let absent = LifecycleState::absent();
    assert_eq!(absent.generation, Generation::new(0));
    assert_eq!(absent.incarnation, Incarnation::new(0));

    let installed = plan_lifecycle_transition(
        &absent,
        &LifecycleEvent::simple(LifecycleEventKind::Install, INITIAL_SYSTEM_EXTENSION_GENERATION, Incarnation::new(0)),
        ResourceUsage::default(),
        resources().max_restart_attempts,
    )
    .expect("first activation");
    assert_eq!(installed.generation, INITIAL_SYSTEM_EXTENSION_GENERATION);
    assert_eq!(installed.incarnation, Incarnation::new(0));

    let running = running_state();
    let failed = plan_lifecycle_transition(
        &running,
        &LifecycleEvent {
            kind: LifecycleEventKind::Failure,
            generation: running.generation,
            incarnation: running.incarnation,
            next_generation: None,
            checkpoint_ref: None,
            failure_class: Some(FailureClass::Retryable),
        },
        ResourceUsage::default(),
        resources().max_restart_attempts,
    )
    .expect("failure");
    let restarting = transition(&failed, LifecycleEventKind::BeginRestart);
    let starting = transition(&restarting, LifecycleEventKind::BeginStart);
    let restarted = transition(&starting, LifecycleEventKind::StartSucceeded);
    assert_eq!(restarted.generation, running.generation);
    assert_eq!(restarted.incarnation, Incarnation::new(1));

    // stale generation
    let stale_gen = plan_lifecycle_transition(
        &installed,
        &LifecycleEvent::simple(LifecycleEventKind::Admit, Generation::new(0), Incarnation::new(0)),
        ResourceUsage::default(),
        resources().max_restart_attempts,
    )
    .expect_err("stale generation");
    assert!(stale_gen.iter().any(|issue| matches!(issue, LifecycleIssue::StaleGeneration { .. })));

    // stale incarnation
    let stale_inc = plan_lifecycle_transition(
        &installed,
        &LifecycleEvent::simple(LifecycleEventKind::Admit, installed.generation, Incarnation::new(9)),
        ResourceUsage::default(),
        resources().max_restart_attempts,
    )
    .expect_err("stale incarnation");
    assert!(stale_inc.iter().any(|issue| matches!(issue, LifecycleIssue::StaleIncarnation { .. })));

    // checked overflow at u64::MAX, including a value above 2^63
    let high = Generation::new(u64::MAX);
    assert_eq!(high.get(), u64::MAX);
    assert!(high.get() > (1u64 << 63));
    let mut exhausted = installed;
    exhausted.generation = Generation::new(u64::MAX);
    let overflow = plan_lifecycle_transition(
        &exhausted,
        &LifecycleEvent {
            kind: LifecycleEventKind::BeginUpgrade,
            generation: Generation::new(u64::MAX),
            incarnation: Incarnation::new(0),
            next_generation: Some(Generation::new(0)),
            checkpoint_ref: None,
            failure_class: None,
        },
        ResourceUsage::default(),
        resources().max_restart_attempts,
    )
    .expect_err("generation overflow");
    assert!(overflow.iter().any(|issue| matches!(issue, LifecycleIssue::GenerationOverflow)));
}

// r[verify molten.system_extension.lifecycle]
#[test]
fn full_width_generation_and_incarnation_increment_without_wraparound() {
    let mut running = running_state();
    running.generation = Generation::new(u64::MAX - 1);
    let event = LifecycleEvent {
        next_generation: Some(Generation::new(u64::MAX)),
        ..LifecycleEvent::simple(LifecycleEventKind::BeginUpgrade, running.generation, running.incarnation)
    };
    let upgraded = plan_lifecycle_transition(&running, &event, ResourceUsage::default(), 3)
        .expect("full-width generation accepted");
    assert_eq!(upgraded.generation.get(), u64::MAX);

    let mut failed = running;
    failed.phase = LifecyclePhase::Failed;
    failed.incarnation = Incarnation::new(u64::MAX - 1);
    let restart = LifecycleEvent::simple(LifecycleEventKind::BeginRestart, failed.generation, failed.incarnation);
    let restarted = plan_lifecycle_transition(&failed, &restart, ResourceUsage::default(), 3)
        .expect("full-width incarnation accepted");
    assert_eq!(restarted.incarnation.get(), u64::MAX);

    failed.incarnation = Incarnation::new(u64::MAX);
    let restart = LifecycleEvent::simple(LifecycleEventKind::BeginRestart, failed.generation, failed.incarnation);
    let issues = plan_lifecycle_transition(&failed, &restart, ResourceUsage::default(), 3)
        .expect_err("incarnation increment at maximum must not wrap");
    assert!(issues.contains(&LifecycleIssue::IncarnationOverflow));
}
