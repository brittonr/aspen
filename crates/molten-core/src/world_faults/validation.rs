use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

const REQUIRED_SCHEDULE_POSITION_COUNT: u32 = 4;
const REQUIRED_CONTENDER_COUNT: usize = 2;

// r[impl molten.world_faults.profile]
pub fn validate_chaos_profile(profile: &ChaosSpec) -> Vec<ChaosError> {
    let mut issues = Vec::new();
    if profile.schema != WORLD_FAULT_PROFILE_SCHEMA {
        issues.push(ChaosError::SchemaMismatch("world-fault-profile"));
    }
    validate_non_empty(crate::shared::FieldTag("profile-name"), &profile.profile_name, &mut issues);
    validate_non_empty(crate::shared::FieldTag("source-revision"), &profile.source_revision, &mut issues);
    validate_ref(crate::shared::FieldTag("inventory-ref"), &profile.inventory_ref, &mut issues);
    validate_limits(profile.limits, &mut issues);
    issues.extend(validate_committed_listener_case(&profile.subscriber));
    check_bound(
        "adapters",
        crate::shared::UsizeBound {
            actual: profile.adapters.len(),
            maximum: profile.limits.max_adapters,
        },
        &mut issues,
    );
    check_bound(
        "cases",
        crate::shared::UsizeBound {
            actual: profile.cases.len(),
            maximum: profile.limits.max_cases,
        },
        &mut issues,
    );
    check_bound(
        "schedules",
        crate::shared::UsizeBound {
            actual: profile.schedules.len(),
            maximum: profile.limits.max_schedules,
        },
        &mut issues,
    );

    let inventory = standard_chaos_mutation_manifest();
    let owner_by_mutation = inventory
        .rows
        .iter()
        .map(|row| (row.mutation, row.owner))
        .collect::<alloc::collections::BTreeMap<_, _>>();
    let required_phases = inventory
        .rows
        .iter()
        .map(|row| (row.mutation, row.required_phases.iter().copied().collect::<alloc::collections::BTreeSet<_>>()))
        .collect::<alloc::collections::BTreeMap<_, _>>();

    let adapters = validate_adapters(&profile.adapters, &mut issues);
    validate_cases(profile, &owner_by_mutation, &required_phases, &adapters, &mut issues);
    validate_schedules(profile, &mut issues);
    issues.sort();
    issues.dedup();
    debug_assert!(issues.windows(2).all(|pair| pair[0] < pair[1]));
    debug_assert!(!issues.is_empty() || profile.schema == WORLD_FAULT_PROFILE_SCHEMA);
    issues
}

fn validate_limits(limits: ChaosLimits, issues: &mut Vec<ChaosError>) {
    for (field, value, maximum) in [
        ("max-cases", limits.max_cases, MAX_WORLD_FAULT_CASES),
        ("max-schedules", limits.max_schedules, MAX_WORLD_FAULT_SCHEDULES),
        ("max-schedule-steps", limits.max_schedule_steps, MAX_WORLD_FAULT_SCHEDULE_STEPS),
        ("max-adapters", limits.max_adapters, MAX_WORLD_FAULT_ADAPTERS),
        ("max-observations", limits.max_observations, MAX_WORLD_FAULT_OBSERVATIONS),
        ("max-unsupported-rows", limits.max_unsupported_rows, MAX_WORLD_FAULT_UNSUPPORTED_ROWS),
    ] {
        if value == 0 || value > maximum {
            issues.push(ChaosError::InvalidLimit(field));
        }
    }
    if limits.max_restarts == 0 || limits.max_restarts > MAX_WORLD_FAULT_RESTARTS {
        issues.push(ChaosError::InvalidLimit("max-restarts"));
    }
}

fn validate_adapters(
    adapter_list: &[ChaosAdapterBinding],
    issues: &mut Vec<ChaosError>,
) -> alloc::collections::BTreeMap<String, ChaosTamperOwner> {
    let mut adapters = alloc::collections::BTreeMap::new();
    let mut owners = alloc::collections::BTreeSet::new();
    for adapter in adapter_list {
        validate_non_empty(crate::shared::FieldTag("adapter-id"), &adapter.adapter_id, issues);
        validate_non_empty(crate::shared::FieldTag("adapter-profile"), &adapter.profile, issues);
        validate_ref(crate::shared::FieldTag("adapter-implementation-ref"), &adapter.implementation_ref, issues);
        validate_ref(crate::shared::FieldTag("semantic-phase-map-ref"), &adapter.semantic_phase_map_ref, issues);
        if adapters.insert(adapter.adapter_id.clone(), adapter.owner).is_some() {
            issues.push(ChaosError::DuplicateAdapter(adapter.adapter_id.clone()));
        }
        owners.insert(adapter.owner);
    }
    for owner in ChaosTamperKind::ALL.into_iter().map(expected_owner).collect::<alloc::collections::BTreeSet<_>>() {
        if !owners.contains(&owner) {
            issues.push(ChaosError::AdapterOwnerMissing(owner));
        }
    }
    debug_assert!(adapters.len() <= adapter_list.len());
    debug_assert!(owners.len() <= adapter_list.len());
    adapters
}

fn validate_cases(
    profile: &ChaosSpec,
    owner_by_mutation: &alloc::collections::BTreeMap<ChaosTamperKind, ChaosTamperOwner>,
    required_phases: &alloc::collections::BTreeMap<ChaosTamperKind, alloc::collections::BTreeSet<FaultPhase>>,
    adapters: &alloc::collections::BTreeMap<String, ChaosTamperOwner>,
    issues: &mut Vec<ChaosError>,
) {
    let mut case_ids = alloc::collections::BTreeSet::new();
    let mut covered = alloc::collections::BTreeMap::<ChaosTamperKind, alloc::collections::BTreeSet<FaultPhase>>::new();
    for case in &profile.cases {
        validate_non_empty(crate::shared::FieldTag("case-id"), &case.case_id, issues);
        validate_ref(crate::shared::FieldTag("operation-id"), &case.operation_id, issues);
        validate_ref(crate::shared::FieldTag("pre-state-ref"), &case.pre_state_ref, issues);
        if !case_ids.insert(case.case_id.clone()) {
            issues.push(ChaosError::DuplicateCase(case.case_id.clone()));
        }
        let Some(owner) = owner_by_mutation.get(&case.mutation) else {
            issues.push(ChaosError::CaseMutationMissing(case.mutation));
            continue;
        };
        if adapters.get(&case.adapter_id) != Some(owner) {
            issues.push(ChaosError::CaseAdapterMissing(case.adapter_id.clone()));
        }
        if !required_phases.get(&case.mutation).is_some_and(|phases| phases.contains(&case.phase)) {
            issues.push(ChaosError::CasePhaseNotRequired {
                mutation: case.mutation,
                phase: case.phase,
            });
        }
        let expected_decision = if case.mutation == ChaosTamperKind::Witness {
            RecoveryClass::ManualReview
        } else {
            expected_recovery_for_phase(case.phase)
        };
        if case.expected_decision != expected_decision {
            issues.push(ChaosError::CaseExpectedDecisionMismatch {
                case_id: case.case_id.clone(),
                expected: expected_decision,
                actual: case.expected_decision,
            });
        }
        covered.entry(case.mutation).or_default().insert(case.phase);
    }
    for (mutation, phases) in required_phases {
        for phase in phases {
            if !covered.get(mutation).is_some_and(|observed| observed.contains(phase)) {
                issues.push(ChaosError::MissingRequiredPhase {
                    mutation: *mutation,
                    phase: *phase,
                });
            }
        }
    }
    debug_assert!(case_ids.len() <= profile.cases.len());
    debug_assert!(covered.len() <= profile.cases.len());
}

fn validate_schedules(profile: &ChaosSpec, issues: &mut Vec<ChaosError>) {
    let mut schedule_ids = alloc::collections::BTreeSet::new();
    let mut mutations = alloc::collections::BTreeSet::new();
    let mut total_steps = 0_usize;
    for schedule in &profile.schedules {
        validate_non_empty(crate::shared::FieldTag("schedule-id"), &schedule.schedule_id, issues);
        if !schedule_ids.insert(schedule.schedule_id.clone()) {
            issues.push(ChaosError::DuplicateSchedule(schedule.schedule_id.clone()));
        }
        if !mutations.insert(schedule.mutation) {
            issues.push(duplicate_mutation_issue(schedule.mutation));
        }
        total_steps = total_steps.saturating_add(schedule.steps.len());
        validate_schedule(schedule, issues);
    }
    if total_steps > profile.limits.max_schedule_steps {
        issues.push(ChaosError::ScheduleStepBoundExceeded {
            actual: total_steps,
            maximum: profile.limits.max_schedule_steps,
        });
    }
    for mutation in ChaosTamperKind::CONCURRENT {
        if !mutations.contains(&mutation) {
            issues.push(ChaosError::ScheduleMutationMismatch(mutation));
        }
    }
    debug_assert!(schedule_ids.len() <= profile.schedules.len());
    debug_assert!(mutations.len() <= profile.schedules.len());
}

fn duplicate_mutation_issue(mutation: ChaosTamperKind) -> ChaosError {
    ChaosError::DuplicateSchedule(mutation.as_str().to_string())
}

fn validate_schedule(schedule: &ConcurrentSchedule, issues: &mut Vec<ChaosError>) {
    let mut positions = alloc::collections::BTreeSet::new();
    let mut operations = alloc::collections::BTreeSet::new();
    let mut expected_generation = None;
    let mut expected_pre_state = None;
    for step in &schedule.steps {
        if step.mutation != schedule.mutation {
            issues.push(ChaosError::ScheduleMutationMismatch(step.mutation));
        }
        validate_ref(crate::shared::FieldTag("schedule-operation-id"), &step.operation_id, issues);
        validate_ref(crate::shared::FieldTag("schedule-pre-state-ref"), &step.pre_state_ref, issues);
        validate_non_empty(crate::shared::FieldTag("schedule-node-id"), &step.node_id, issues);
        if step.node_generation == 0 {
            issues.push(ChaosError::ScheduleNodeGenerationZero(step.node_id.clone()));
        }
        positions.insert(step.position);
        operations.insert(step.operation_id.clone());
        if expected_generation
            .replace(step.expected_generation)
            .is_some_and(|prior| prior != step.expected_generation)
        {
            issues.push(ChaosError::ConcurrentBindingMismatch(step.operation_id.clone()));
        }
        if expected_pre_state
            .replace(step.pre_state_ref.as_str())
            .is_some_and(|prior| prior != step.pre_state_ref)
        {
            issues.push(ChaosError::ConcurrentBindingMismatch(step.operation_id.clone()));
        }
    }
    if operations.len() != REQUIRED_CONTENDER_COUNT {
        issues.push(ChaosError::ScheduleOperationMissing(schedule.schedule_id.clone()));
    }
    for expected in 0..REQUIRED_SCHEDULE_POSITION_COUNT {
        if !positions.contains(&expected) {
            issues.push(ChaosError::SchedulePositionGap {
                schedule_id: schedule.schedule_id.clone(),
                expected,
                actual: positions.iter().next_back().copied().unwrap_or_default(),
            });
        }
    }
    debug_assert!(positions.len() <= schedule.steps.len());
    debug_assert!(operations.len() <= schedule.steps.len());
}

fn expected_owner(mutation: ChaosTamperKind) -> ChaosTamperOwner {
    standard_chaos_mutation_manifest()
        .rows
        .into_iter()
        .find(|row| row.mutation == mutation)
        .map(|row| row.owner)
        .unwrap_or(ChaosTamperOwner::WorldCommit)
}

fn validate_non_empty(field: crate::shared::FieldTag, value: &str, issues: &mut Vec<ChaosError>) {
    if value.is_empty() {
        issues.push(ChaosError::EmptyIdentifier(field.0));
    }
}

fn validate_ref(field: crate::shared::FieldTag, value: &str, issues: &mut Vec<ChaosError>) {
    if !is_blake3_ref(value) {
        issues.push(ChaosError::MalformedReference {
            field: field.0,
            value: value.to_string(),
        });
    }
}

fn check_bound(field: &'static str, bound: crate::shared::UsizeBound, issues: &mut Vec<ChaosError>) {
    if bound.actual == 0 || bound.actual > bound.maximum {
        issues.push(ChaosError::BoundExceeded {
            field,
            actual: bound.actual,
            maximum: bound.maximum,
        });
    }
}
