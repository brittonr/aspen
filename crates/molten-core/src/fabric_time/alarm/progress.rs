// r[impl molten.modularity.fabric_boundary.core]
// r[impl molten.modularity.fabric_boundary.core.plan]
// The transition is pure: callers provide the observed time and queue capacity.
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TimerPollInput {
    pub active_generation: u64,
    pub now_ticks: u64,
    pub delivery_slots: u64,
}

#[derive(Debug, Clone, Copy)]
struct TimerDueTiming {
    periods_due: u64,
    lateness: u64,
}

pub fn poll_timer(
    state: &super::TimerState,
    input: TimerPollInput,
) -> Result<super::TimerTransition, super::TimerError> {
    if state.phase != super::TimerPhase::Scheduled {
        return Err(super::TimerError::TerminalTimer(state.phase));
    }
    if state.key.generation != input.active_generation {
        let mut next = state.clone();
        next.phase = super::TimerPhase::Cancelled;
        return Ok(super::TimerTransition {
            next,
            action: super::TimerAction::DiscardedStaleGeneration,
            delivery_count: 0,
            skipped_count: 0,
            lateness_ticks: 0,
        });
    }
    if input.now_ticks < state.next_deadline_ticks {
        return Ok(unchanged_transition(state, super::TimerAction::NotDue));
    }

    let lateness = input.now_ticks.saturating_sub(state.next_deadline_ticks);
    let periods_due = periods_due(state.kind, lateness)?;
    let timing = TimerDueTiming { periods_due, lateness };
    if is_too_late(state.lateness, lateness) {
        return advance_without_delivery(state, timing, super::TimerAction::DroppedLate);
    }

    let plan = delivery_plan(state.coalescing, periods_due);
    let required_slots = plan
        .deliveries
        .checked_mul(state.resource_charge.delivery_queue_units)
        .ok_or(super::TimerError::Overflow)?;
    if input.delivery_slots < required_slots {
        return overload_transition(state, timing);
    }
    debug_assert_eq!(state.phase, super::TimerPhase::Scheduled);
    debug_assert!(input.now_ticks >= state.next_deadline_ticks);
    advance_with_delivery(state, timing, plan)
}

fn periods_due(kind: super::TimerKind, lateness: u64) -> Result<u64, super::TimerError> {
    match kind {
        super::TimerKind::OneShot => Ok(1),
        super::TimerKind::Periodic { period_ticks } => lateness
            .checked_div(period_ticks)
            .and_then(|missed| missed.checked_add(1))
            .ok_or(super::TimerError::Overflow),
    }
}

/// Deliveries and coalescing skips one poll owes under its coalescing policy.
#[derive(Debug, Clone, Copy)]
struct DeliveryPlan {
    deliveries: u64,
    skipped: u64,
    action: super::TimerAction,
}

fn delivery_plan(policy: super::TimerCoalescingPolicy, periods_due: u64) -> DeliveryPlan {
    let (deliveries, skipped, action) = match policy {
        super::TimerCoalescingPolicy::DeliverEach { max_catch_up } => {
            let delivery_count = periods_due.min(max_catch_up);
            let skipped_count = periods_due.saturating_sub(delivery_count);
            let action = if skipped_count == 0 {
                super::TimerAction::Deliver
            } else {
                super::TimerAction::Coalesced
            };
            (delivery_count, skipped_count, action)
        }
        super::TimerCoalescingPolicy::CoalesceLatest => {
            let skipped_count = periods_due.saturating_sub(1);
            let action = if skipped_count == 0 {
                super::TimerAction::Deliver
            } else {
                super::TimerAction::Coalesced
            };
            (1, skipped_count, action)
        }
        super::TimerCoalescingPolicy::SkipMissed => {
            let skipped_count = periods_due.saturating_sub(1);
            (1, skipped_count, super::TimerAction::Deliver)
        }
    };
    debug_assert!(deliveries <= periods_due || periods_due == 0);
    debug_assert_eq!(deliveries.saturating_add(skipped), periods_due.max(deliveries));
    DeliveryPlan {
        deliveries,
        skipped,
        action,
    }
}

fn is_too_late(policy: super::TimerLatenessPolicy, lateness: u64) -> bool {
    match policy {
        super::TimerLatenessPolicy::DeliverWithin { max_lateness_ticks } => lateness > max_lateness_ticks,
        super::TimerLatenessPolicy::DeliverRegardless => false,
    }
}

fn advance_with_delivery(
    state: &super::TimerState,
    timing: TimerDueTiming,
    plan: DeliveryPlan,
) -> Result<super::TimerTransition, super::TimerError> {
    let DeliveryPlan {
        deliveries,
        skipped,
        action,
    } = plan;
    let mut next = advance_deadline(state, timing.periods_due)?;
    next.fire_count = next.fire_count.checked_add(deliveries).ok_or(super::TimerError::Overflow)?;
    next.skipped_count = next.skipped_count.checked_add(skipped).ok_or(super::TimerError::Overflow)?;
    Ok(super::TimerTransition {
        next,
        action,
        delivery_count: deliveries,
        skipped_count: skipped,
        lateness_ticks: timing.lateness,
    })
}

fn advance_without_delivery(
    state: &super::TimerState,
    timing: TimerDueTiming,
    action: super::TimerAction,
) -> Result<super::TimerTransition, super::TimerError> {
    let mut next = advance_deadline(state, timing.periods_due)?;
    next.skipped_count = next.skipped_count.checked_add(timing.periods_due).ok_or(super::TimerError::Overflow)?;
    Ok(super::TimerTransition {
        next,
        action,
        delivery_count: 0,
        skipped_count: timing.periods_due,
        lateness_ticks: timing.lateness,
    })
}

fn overload_transition(
    state: &super::TimerState,
    timing: TimerDueTiming,
) -> Result<super::TimerTransition, super::TimerError> {
    match state.overload {
        super::TimerOverloadPolicy::RejectAndRetain => Ok(super::TimerTransition {
            next: state.clone(),
            action: super::TimerAction::RetainedOverload,
            delivery_count: 0,
            skipped_count: 0,
            lateness_ticks: timing.lateness,
        }),
        super::TimerOverloadPolicy::Backpressure => Ok(super::TimerTransition {
            next: state.clone(),
            action: super::TimerAction::Backpressure,
            delivery_count: 0,
            skipped_count: 0,
            lateness_ticks: timing.lateness,
        }),
        super::TimerOverloadPolicy::DropDue => {
            advance_without_delivery(state, timing, super::TimerAction::DroppedOverload)
        }
    }
}

fn advance_deadline(state: &super::TimerState, periods_due: u64) -> Result<super::TimerState, super::TimerError> {
    let mut next = state.clone();
    match state.kind {
        super::TimerKind::OneShot => next.phase = super::TimerPhase::Completed,
        super::TimerKind::Periodic { period_ticks } => {
            let advance = period_ticks.checked_mul(periods_due).ok_or(super::TimerError::Overflow)?;
            next.next_deadline_ticks =
                next.next_deadline_ticks.checked_add(advance).ok_or(super::TimerError::Overflow)?;
        }
    }
    Ok(next)
}

fn unchanged_transition(state: &super::TimerState, action: super::TimerAction) -> super::TimerTransition {
    super::TimerTransition {
        next: state.clone(),
        action,
        delivery_count: 0,
        skipped_count: 0,
        lateness_ticks: 0,
    }
}
