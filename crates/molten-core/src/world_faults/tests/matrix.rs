use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

// r[verify molten.world_faults.inventory]
#[test]
fn closed_inventory_is_complete_and_rejects_unregistered_mutation() {
    let inventory = standard_world_mutation_inventory();
    assert!(validate_world_mutation_inventory(&inventory, &registered_world_mutation_names()).is_empty());
    assert_eq!(inventory.rows.len(), REQUIRED_WORLD_MUTATION_COUNT);
    let first = identify_world_mutation_inventory(&inventory).expect("inventory identity");
    let second = identify_world_mutation_inventory(&inventory).expect("stable inventory identity");
    assert_eq!(first, second);

    let mut product = registered_world_mutation_names();
    product.push("unregistered-world-write".to_string());
    assert!(
        validate_world_mutation_inventory(&inventory, &product)
            .contains(&WorldFaultIssue::UnknownProductMutation("unregistered-world-write".to_string()))
    );
}

// r[verify molten.world_faults.profile]
#[test]
fn profile_binds_named_limits_phases_adapters_and_explicit_schedules() {
    let profile = standard_world_fault_profile(TEST_SOURCE_REVISION).expect("fault profile");
    assert!(validate_world_fault_profile(&profile).is_empty());
    assert_eq!(profile.cases.len(), MAX_WORLD_FAULT_CASES);
    assert_eq!(profile.schedules.len(), MAX_WORLD_FAULT_SCHEDULES);
    assert_eq!(
        profile.schedules.iter().map(|schedule| schedule.steps.len()).sum::<usize>(),
        MAX_WORLD_FAULT_SCHEDULE_STEPS
    );
    assert_eq!(
        identify_world_fault_profile(&profile).expect("profile identity"),
        identify_world_fault_profile(&profile).expect("stable profile identity")
    );

    let mut invalid = profile;
    invalid.limits.max_restarts = 0;
    assert!(validate_world_fault_profile(&invalid).contains(&WorldFaultIssue::InvalidLimit("max-restarts")));
}

// r[verify molten.world_faults.interruption]
// r[verify molten.world_faults.receipt]
#[test]
fn bounded_matrix_passes_supported_rows_and_retains_witness_and_physical_nonclaims() {
    let inventory = standard_world_mutation_inventory();
    let profile = standard_world_fault_profile(TEST_SOURCE_REVISION).expect("fault profile");
    let observations = passing_observations(&profile);
    let schedules = passing_schedules(&profile);
    let receipt = build_world_fault_conformance_receipt(
        &inventory,
        &profile,
        &observations,
        schedules,
        exercise_committed_subscriber_case(&profile.subscriber).ok(),
    )
    .expect("bounded conformance receipt");

    assert_eq!(receipt.decision, ConformanceDisposition::Passed);
    assert!(!receipt.results.is_empty());
    assert!(receipt.results.iter().all(|result| result.disposition == ConformanceDisposition::Passed));
    assert!(
        receipt
            .unsupported_rows
            .iter()
            .any(|row| row.reason == UnsupportedReason::IndependentWitnessOwnerUnavailable)
    );
    assert!(
        receipt
            .unsupported_rows
            .iter()
            .any(|row| row.reason == UnsupportedReason::PhysicalFailureProfileNotExercised)
    );
    assert!(!receipt.mutation_authorized_by_evidence);
    assert!(!receipt.cleanup_authorized_by_evidence);
    assert!(validate_world_fault_receipt(&receipt, &profile).is_empty());
}

// r[verify molten.world_faults.recovery]
#[test]
fn success_missing_and_corrupt_observations_fail_conservatively() {
    let inventory = standard_world_mutation_inventory();
    let profile = standard_world_fault_profile(TEST_SOURCE_REVISION).expect("fault profile");
    let mut observations = passing_observations(&profile);
    let target = observations
        .iter_mut()
        .find(|observation| observation.phase == FaultPhase::Uninterrupted)
        .expect("uninterrupted observation");
    target.read_back.status = DurableReadBackStatus::Missing;
    target.read_back.state_ref = None;
    target.read_back.record_ref = None;
    let receipt = build_world_fault_conformance_receipt(
        &inventory,
        &profile,
        &observations,
        passing_schedules(&profile),
        exercise_committed_subscriber_case(&profile.subscriber).ok(),
    )
    .expect("failing receipt remains bounded evidence");
    assert_eq!(receipt.decision, ConformanceDisposition::Failed);
    assert!(receipt.results.iter().any(|result| {
        result.diagnostics.contains(&WorldFaultIssue::SuccessWithoutDurableReadBack(result.case_id.clone()))
    }));

    let mut corrupt = passing_observations(&profile);
    let target = corrupt
        .iter_mut()
        .find(|observation| observation.phase == FaultPhase::BeforeSubmit)
        .expect("before-submit observation");
    target.read_back.status = DurableReadBackStatus::Corrupt;
    let receipt = build_world_fault_conformance_receipt(
        &inventory,
        &profile,
        &corrupt,
        passing_schedules(&profile),
        exercise_committed_subscriber_case(&profile.subscriber).ok(),
    )
    .expect("corrupt receipt");
    assert_eq!(receipt.decision, ConformanceDisposition::Failed);
}

// r[verify molten.world_faults.recovery]
#[test]
fn lost_response_and_local_rollback_never_create_retry_or_witness_claims() {
    let inventory = standard_world_mutation_inventory();
    let profile = standard_world_fault_profile(TEST_SOURCE_REVISION).expect("fault profile");
    let mut observations = passing_observations(&profile);
    let lost = observations
        .iter_mut()
        .find(|observation| observation.phase == FaultPhase::LostResponse)
        .expect("lost-response observation");
    lost.owner_decision = RecoveryClass::SafeToRetry;
    let rollback = observations
        .iter_mut()
        .find(|observation| observation.phase == FaultPhase::ProcessRestart)
        .expect("restart observation");
    rollback.whole_store_rollback = true;
    rollback.owner_decision = RecoveryClass::AlreadyComplete;
    rollback.read_back.status = DurableReadBackStatus::Applied;
    rollback.read_back.state_ref = Some(reference("rolled-back-state"));
    rollback.read_back.record_ref = Some(reference("rolled-back-record"));
    rollback.read_back.independent_witness = false;

    let receipt = build_world_fault_conformance_receipt(
        &inventory,
        &profile,
        &observations,
        passing_schedules(&profile),
        exercise_committed_subscriber_case(&profile.subscriber).ok(),
    )
    .expect("negative conformance receipt");
    assert_eq!(receipt.decision, ConformanceDisposition::Failed);
    assert!(receipt.results.iter().flat_map(|result| &result.diagnostics).any(|issue| {
        matches!(
            issue,
            WorldFaultIssue::UnsafeRetryAfterPossibleSubmit(_) | WorldFaultIssue::LocalRollbackDetectionOverclaim(_)
        )
    }));
}

// r[verify molten.world_faults.concurrency]
#[test]
fn explicit_schedule_allows_one_linearization_and_rejects_two_promotions() {
    let profile = standard_world_fault_profile(TEST_SOURCE_REVISION).expect("fault profile");
    let schedule = profile
        .schedules
        .iter()
        .find(|schedule| schedule.mutation == WorldMutationKind::Promotion)
        .expect("promotion schedule");
    let operations = schedule_operations(schedule);
    let positive = vec![
        concurrent_observation(schedule, &operations[0], ConcurrentOutcome::Applied, 1),
        concurrent_observation(schedule, &operations[1], ConcurrentOutcome::Stale, 0),
    ];
    let passed = evaluate_concurrent_schedule(schedule, positive, all_schedule_choices(schedule));
    assert_eq!(passed.disposition, ConformanceDisposition::Passed);

    let negative = vec![
        concurrent_observation(schedule, &operations[0], ConcurrentOutcome::Applied, 1),
        concurrent_observation(schedule, &operations[1], ConcurrentOutcome::Applied, 1),
    ];
    let failed = evaluate_concurrent_schedule(schedule, negative, all_schedule_choices(schedule));
    assert_eq!(failed.disposition, ConformanceDisposition::Failed);
    assert!(
        failed
            .diagnostics
            .iter()
            .any(|issue| matches!(issue, WorldFaultIssue::MultipleLinearizations { .. }))
    );
    assert!(
        failed
            .diagnostics
            .iter()
            .any(|issue| matches!(issue, WorldFaultIssue::DuplicateEffectRelease { .. }))
    );
}

// r[verify molten.world_faults.concurrency]
#[test]
fn schedules_reuse_the_existing_fabric_simulation_choice_function() {
    let profile = standard_world_fault_profile(TEST_SOURCE_REVISION).expect("fault profile");
    let schedule = profile.schedules.first().expect("first schedule");
    let choices = eligible_world_fault_choices(schedule, WORLD_FAULT_SCHEDULE_FIRST_POSITION);
    let world = scheduler_world();
    let transition = crate::fabric_simulation::select_simulation_choice(
        &world,
        &crate::fabric_simulation::SimulationSchedulerState::default(),
        &choices,
        None,
    )
    .expect("existing deterministic scheduler selects a world-fault choice");
    assert_eq!(transition.record.eligible, choices);
}
