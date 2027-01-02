//! Pure scheduler-capacity planning, fencing, and accounting.

#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
mod identity;
mod usage;

pub use usage::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    pub profile_ref: String,
    pub generation: u64,
    pub runnable_slots: u64,
    pub terminal_retention_slots: u64,
    pub physical_runnable_slots: u64,
    pub queue_slots: u64,
    pub concurrency_slots: u64,
    pub total_slots: u64,
    pub plan_ref: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlanIssue {
    ZeroGeneration,
    ZeroLimit(&'static str),
    QueueExceedsRunnables,
    ConcurrencyExceedsRunnables,
    HardLimitExceeded {
        field: &'static str,
        actual: u64,
        maximum: u64,
    },
    CountUnrepresentable(&'static str),
    AllocationArithmeticOverflow,
}

// r[impl molten.fabric_time.scheduler_capacity.plan]
pub fn derive(profile: &super::super::AdmittedTimeProfile, generation: u64) -> Result<Plan, PlanIssue> {
    if generation == 0 {
        return Err(PlanIssue::ZeroGeneration);
    }
    validate_positive("runnable-slots", profile.max_runnables)?;
    validate_positive("queue-slots", profile.max_scheduler_queue_depth)?;
    validate_positive("concurrency-slots", profile.max_scheduler_concurrency)?;
    for (field, actual, maximum) in [
        ("runnable-slots", profile.max_runnables, super::super::admission::MAX_PROFILE_RUNNABLES),
        ("queue-slots", profile.max_scheduler_queue_depth, super::super::admission::MAX_PROFILE_QUEUE_DEPTH),
        (
            "concurrency-slots",
            profile.max_scheduler_concurrency,
            super::super::admission::MAX_PROFILE_CONCURRENCY,
        ),
    ] {
        validate_maximum(field, crate::shared::U64Bound { actual, maximum })?;
    }
    if profile.max_scheduler_queue_depth > profile.max_runnables {
        return Err(PlanIssue::QueueExceedsRunnables);
    }
    if profile.max_scheduler_concurrency > profile.max_runnables {
        return Err(PlanIssue::ConcurrencyExceedsRunnables);
    }
    validate_count("runnable-slots", profile.max_runnables)?;
    validate_count("queue-slots", profile.max_scheduler_queue_depth)?;
    validate_count("concurrency-slots", profile.max_scheduler_concurrency)?;
    let terminal_retention_slots = profile.max_runnables;
    let physical_runnable_slots = profile
        .max_runnables
        .checked_add(terminal_retention_slots)
        .ok_or(PlanIssue::AllocationArithmeticOverflow)?;
    validate_count("physical-runnable-slots", physical_runnable_slots)?;
    let total_slots = checked_total(SlotTotals {
        runnable_slots: physical_runnable_slots,
        queue_slots: profile.max_scheduler_queue_depth,
        concurrency_slots: profile.max_scheduler_concurrency,
    })?;
    let plan_ref = identity::plan(&identity::PlanInput {
        profile_ref: &profile.profile_ref,
        generation,
        runnable_slots: profile.max_runnables,
        terminal_retention_slots,
        physical_runnable_slots,
        queue_slots: profile.max_scheduler_queue_depth,
        concurrency_slots: profile.max_scheduler_concurrency,
        total_slots,
    });
    debug_assert!(total_slots >= physical_runnable_slots);
    debug_assert!(generation > 0);
    Ok(Plan {
        profile_ref: profile.profile_ref.clone(),
        generation,
        runnable_slots: profile.max_runnables,
        terminal_retention_slots,
        physical_runnable_slots,
        queue_slots: profile.max_scheduler_queue_depth,
        concurrency_slots: profile.max_scheduler_concurrency,
        total_slots,
        plan_ref,
    })
}

fn validate_positive(field: &'static str, value: u64) -> Result<(), PlanIssue> {
    if value == 0 {
        Err(PlanIssue::ZeroLimit(field))
    } else {
        Ok(())
    }
}

fn validate_maximum(field: &'static str, bound: crate::shared::U64Bound) -> Result<(), PlanIssue> {
    if bound.actual > bound.maximum {
        Err(PlanIssue::HardLimitExceeded {
            field,
            actual: bound.actual,
            maximum: bound.maximum,
        })
    } else {
        Ok(())
    }
}

fn validate_count(field: &'static str, value: u64) -> Result<(), PlanIssue> {
    validate_count_against(field, crate::shared::U64Bound {
        actual: value,
        maximum: platform_maximum(),
    })
}

#[cfg(target_pointer_width = "64")]
const fn platform_maximum() -> u64 {
    u64::MAX
}

#[cfg(target_pointer_width = "32")]
const fn platform_maximum() -> u64 {
    u64::from(u32::MAX)
}

#[cfg(target_pointer_width = "16")]
const fn platform_maximum() -> u64 {
    u64::from(u16::MAX)
}

fn validate_count_against(field: &'static str, bound: crate::shared::U64Bound) -> Result<(), PlanIssue> {
    if bound.actual > bound.maximum {
        Err(PlanIssue::CountUnrepresentable(field))
    } else {
        Ok(())
    }
}

struct SlotTotals {
    runnable_slots: u64,
    queue_slots: u64,
    concurrency_slots: u64,
}

fn checked_total(slots: SlotTotals) -> Result<u64, PlanIssue> {
    slots
        .runnable_slots
        .checked_add(slots.queue_slots)
        .and_then(|sum| sum.checked_add(slots.concurrency_slots))
        .ok_or(PlanIssue::AllocationArithmeticOverflow)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Observation {
    pub plan_ref: String,
    pub profile_ref: String,
    pub generation: u64,
    pub runnable_usage: u64,
    pub queue_usage: u64,
    pub runnable_high_water: u64,
    pub queue_high_water: u64,
    pub exhaustion_count: u64,
    pub is_released: bool,
    pub observation_ref: String,
    pub non_claims: Vec<&'static str>,
}

// r[impl molten.fabric_time.scheduler_capacity.observation]
pub fn observe(state: &UseState) -> Observation {
    let observation_ref = identity::observation(state);
    let observation = Observation {
        plan_ref: state.plan_ref.clone(),
        profile_ref: state.profile_ref.clone(),
        generation: state.generation,
        runnable_usage: state.runnable_usage,
        queue_usage: state.queue_usage,
        runnable_high_water: state.runnable_high_water,
        queue_high_water: state.queue_high_water,
        exhaustion_count: state.exhaustion_count,
        is_released: state.is_released,
        observation_ref,
        non_claims: vec![
            "does-not-prove-global-latency",
            "does-not-prove-fairness",
            "does-not-prove-liveness",
            "does-not-prove-host-memory-stability",
            "does-not-prove-whole-runtime-zero-allocation",
        ],
    };
    debug_assert_eq!(observation.plan_ref, state.plan_ref);
    debug_assert_eq!(observation.non_claims.len(), 5);
    observation
}

#[cfg(test)]
mod tests;
