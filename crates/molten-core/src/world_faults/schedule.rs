use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

// r[impl molten.world_faults.concurrency]
pub fn eligible_chaos_choices(
    schedule: &ConcurrentSchedule,
    position: u32,
) -> Vec<crate::fabric_simulation::EligibleChoice> {
    let mut choices = schedule
        .steps
        .iter()
        .filter(|step| step.position == position)
        .map(|step| crate::fabric_simulation::EligibleChoice {
            kind: scheduler_choice_kind(step.interleaving),
            choice_id: format!(
                "{}:{}:{}:{}",
                schedule.schedule_id,
                step.position,
                step.operation_id,
                step.interleaving.as_str()
            ),
            node_id: step.node_id.clone(),
            generation: step.node_generation,
            ready_at_tick: u64::from(step.position),
        })
        .collect::<Vec<_>>();
    choices.sort();
    debug_assert!(choices.windows(2).all(|pair| pair[0] <= pair[1]));
    debug_assert!(choices.iter().all(|choice| choice.ready_at_tick == u64::from(position)));
    choices
}

// r[impl molten.world_faults.concurrency]
pub fn evaluate_concurrent_timetable(
    schedule: &ConcurrentSchedule,
    observations: Vec<ConcurrentOperationSighting>,
    scheduler_choices: Vec<crate::fabric_simulation::EligibleChoice>,
) -> ConcurrentScheduleResult {
    if schedule.mutation == ChaosTamperKind::Witness {
        return ConcurrentScheduleResult {
            schedule_id: schedule.schedule_id.clone(),
            observations,
            scheduler_choices,
            disposition: ConformanceDisposition::Unsupported,
            diagnostics: Vec::new(),
        };
    }

    let mut diagnostics = validate_timetable_observations(schedule, &observations);
    diagnostics.extend(check_timetable_invariants(schedule, &observations));
    diagnostics.sort();
    diagnostics.dedup();
    debug_assert_ne!(schedule.mutation, ChaosTamperKind::Witness);
    debug_assert!(diagnostics.windows(2).all(|pair| pair[0] < pair[1]));
    ConcurrentScheduleResult {
        schedule_id: schedule.schedule_id.clone(),
        observations,
        scheduler_choices,
        disposition: if diagnostics.is_empty() {
            ConformanceDisposition::Passed
        } else {
            ConformanceDisposition::Failed
        },
        diagnostics,
    }
}

fn validate_timetable_observations(
    schedule: &ConcurrentSchedule,
    observations: &[ConcurrentOperationSighting],
) -> Vec<ChaosError> {
    let mut diagnostics = Vec::with_capacity(WORLD_FAULT_STEPS_PER_SCHEDULE);
    let expected = schedule
        .steps
        .iter()
        .map(|step| step.operation_id.clone())
        .collect::<alloc::collections::BTreeSet<_>>();
    let mut observed = alloc::collections::BTreeMap::new();
    for observation in observations {
        if observed.insert(observation.operation_id.clone(), observation).is_some()
            || !expected.contains(&observation.operation_id)
        {
            diagnostics.push(ChaosError::ConcurrentObservationUnexpected(observation.operation_id.clone()));
        }
        if has_binding_mismatch(schedule, observation) {
            diagnostics.push(ChaosError::ConcurrentBindingMismatch(observation.operation_id.clone()));
        }
        if observation.effect_release_count > 1 {
            diagnostics.push(ChaosError::DuplicateEffectRelease {
                operation_id: observation.operation_id.clone(),
                count: observation.effect_release_count,
            });
        }
    }
    for operation in &expected {
        if !observed.contains_key(operation) {
            diagnostics.push(ChaosError::ConcurrentObservationMissing(operation.clone()));
        }
    }
    debug_assert!(observed.len() <= observations.len());
    debug_assert!(!diagnostics.is_empty() || observed.len() == expected.len());
    diagnostics
}

fn has_binding_mismatch(schedule: &ConcurrentSchedule, observation: &ConcurrentOperationSighting) -> bool {
    observation.mutation != schedule.mutation
        || schedule.steps.iter().any(|step| {
            step.operation_id == observation.operation_id
                && (step.expected_generation != observation.expected_generation
                    || step.pre_state_ref != observation.pre_state_ref)
        })
}

fn check_timetable_invariants(
    schedule: &ConcurrentSchedule,
    observations: &[ConcurrentOperationSighting],
) -> Vec<ChaosError> {
    let mut diagnostics = Vec::with_capacity(2);
    let applied = observations
        .iter()
        .filter(|observation| observation.outcome == ConcurrentOutcome::Applied)
        .collect::<Vec<_>>();
    if applied.len() > 1 {
        diagnostics.push(ChaosError::MultipleLinearizations {
            schedule_id: schedule.schedule_id.clone(),
            generation: applied
                .first()
                .map_or(WORLD_FAULT_OPERATION_GENERATION, |observation| observation.expected_generation),
        });
    }
    if matches!(schedule.mutation, ChaosTamperKind::Promotion | ChaosTamperKind::Outbox) {
        let released = observations
            .iter()
            .fold(0_u32, |total, observation| total.saturating_add(observation.effect_release_count));
        if released > 1 {
            diagnostics.push(ChaosError::DuplicateEffectRelease {
                operation_id: schedule.schedule_id.clone(),
                count: released,
            });
        }
    }
    debug_assert!(applied.len() <= observations.len());
    debug_assert!(!diagnostics.is_empty() || applied.len() <= 1);
    diagnostics
}

fn scheduler_choice_kind(interleaving: InterleavingPoint) -> crate::fabric_simulation::SchedulerChoiceKind {
    match interleaving {
        InterleavingPoint::Prepare | InterleavingPoint::CurrentFactRecheck => {
            crate::fabric_simulation::SchedulerChoiceKind::Runnable
        }
        InterleavingPoint::BeforeLinearization | InterleavingPoint::AfterLinearization => {
            crate::fabric_simulation::SchedulerChoiceKind::StorageCompletion
        }
        InterleavingPoint::DurableReadBack => crate::fabric_simulation::SchedulerChoiceKind::ProcessLifecycle,
        InterleavingPoint::Finish => crate::fabric_simulation::SchedulerChoiceKind::Runnable,
    }
}
