//! Fenced scheduler-capacity usage accounting against a derived plan.

#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UseState {
    pub plan_ref: String,
    pub profile_ref: String,
    pub generation: u64,
    pub runnable_usage: u64,
    pub queue_usage: u64,
    pub runnable_high_water: u64,
    pub queue_high_water: u64,
    pub exhaustion_count: u64,
    pub is_released: bool,
}

impl UseState {
    pub fn activated(plan: &super::Plan) -> Self {
        Self {
            plan_ref: plan.plan_ref.clone(),
            profile_ref: plan.profile_ref.clone(),
            generation: plan.generation,
            runnable_usage: 0,
            queue_usage: 0,
            runnable_high_water: 0,
            queue_high_water: 0,
            exhaustion_count: 0,
            is_released: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UseDecisionKind {
    Admit,
    Exhausted,
    StaleGeneration,
    ProfileMismatch,
    PlanMismatch,
    Released,
    Underflow,
    Overflow,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UseDecision {
    pub kind: UseDecisionKind,
    pub next: UseState,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UseRequest {
    pub runnable_delta: i64,
    pub queue_delta: i64,
}

// r[impl molten.fabric_time.scheduler_capacity.steady_state]
// r[impl molten.fabric_time.scheduler_capacity.boundary]
pub fn apply_use(
    plan: &super::Plan,
    state: &UseState,
    profile_ref: &str,
    generation: u64,
    request: UseRequest,
) -> UseDecision {
    let (runnable_usage, queue_usage) = match preview_use(plan, state, profile_ref, generation, request) {
        Ok(usage) => usage,
        Err(UseDecisionKind::Exhausted) => {
            let mut next = state.clone();
            next.exhaustion_count = next.exhaustion_count.saturating_add(1);
            return UseDecision {
                kind: UseDecisionKind::Exhausted,
                next,
            };
        }
        Err(kind) => return unchanged(state, kind),
    };
    let mut next = state.clone();
    publish_use(&mut next, (runnable_usage, queue_usage));
    debug_assert_eq!(next.runnable_usage, runnable_usage);
    debug_assert_eq!(next.queue_usage, queue_usage);
    UseDecision {
        kind: UseDecisionKind::Admit,
        next,
    }
}

/// Stage checked usage without allocating/copying identity-bearing state.
pub fn preview_use(
    plan: &super::Plan,
    state: &UseState,
    profile_ref: &str,
    generation: u64,
    request: UseRequest,
) -> Result<(u64, u64), UseDecisionKind> {
    if state.is_released {
        return Err(UseDecisionKind::Released);
    }
    if state.plan_ref != plan.plan_ref {
        return Err(UseDecisionKind::PlanMismatch);
    }
    if state.profile_ref != profile_ref || plan.profile_ref != profile_ref {
        return Err(UseDecisionKind::ProfileMismatch);
    }
    if state.generation != generation || plan.generation != generation {
        return Err(UseDecisionKind::StaleGeneration);
    }
    let runnable_usage = apply_delta(state.runnable_usage, request.runnable_delta)
        .ok_or_else(|| delta_error(state.runnable_usage, request.runnable_delta))?;
    let queue_usage = apply_delta(state.queue_usage, request.queue_delta)
        .ok_or_else(|| delta_error(state.queue_usage, request.queue_delta))?;
    if runnable_usage > plan.runnable_slots || queue_usage > plan.queue_slots {
        return Err(UseDecisionKind::Exhausted);
    }
    debug_assert!(runnable_usage <= plan.runnable_slots);
    debug_assert!(queue_usage <= plan.queue_slots);
    Ok((runnable_usage, queue_usage))
}

/// Publish usage previously staged by `preview_use` for this state and plan.
pub fn publish_use(state: &mut UseState, usage: (u64, u64)) {
    state.runnable_usage = usage.0;
    state.queue_usage = usage.1;
    state.runnable_high_water = state.runnable_high_water.max(usage.0);
    state.queue_high_water = state.queue_high_water.max(usage.1);
}

fn apply_delta(current: u64, delta: i64) -> Option<u64> {
    if delta >= 0 {
        current.checked_add(delta.unsigned_abs())
    } else {
        current.checked_sub(delta.unsigned_abs())
    }
}

fn delta_error(current: u64, delta: i64) -> UseDecisionKind {
    if delta < 0 && delta.unsigned_abs() > current {
        UseDecisionKind::Underflow
    } else {
        UseDecisionKind::Overflow
    }
}

fn unchanged(state: &UseState, kind: UseDecisionKind) -> UseDecision {
    UseDecision {
        kind,
        next: state.clone(),
    }
}

// r[impl molten.fabric_time.scheduler_capacity.steady_state]
pub fn release(state: &UseState) -> UseState {
    let mut next = state.clone();
    next.runnable_usage = 0;
    next.queue_usage = 0;
    next.is_released = true;
    next
}
