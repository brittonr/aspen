#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
mod progress;

pub use progress::*;

mod spec {
    #[cfg(not(any(feature = "std", test)))]
    #[allow(unused_imports)]
    use crate::no_std_prelude::*;
    #[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
    pub struct TimerKey {
        pub service_id: String,
        pub generation: u64,
        pub sequence: u64,
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    #[octet::sealed_enum]
    pub enum TimerKind {
        OneShot,
        Periodic { period_ticks: u64 },
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    #[octet::sealed_enum]
    pub enum TimerCoalescingPolicy {
        DeliverEach { max_catch_up: u64 },
        CoalesceLatest,
        SkipMissed,
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    #[octet::sealed_enum]
    pub enum TimerLatenessPolicy {
        DeliverWithin { max_lateness_ticks: u64 },
        DeliverRegardless,
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    #[octet::sealed_enum]
    pub enum TimerOverloadPolicy {
        RejectAndRetain,
        Backpressure,
        DropDue,
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct TimerResourceCharge {
        pub timer_slots: u64,
        pub delivery_queue_units: u64,
    }

    impl TimerResourceCharge {
        pub const fn single_slot() -> Self {
            Self {
                timer_slots: 1,
                delivery_queue_units: 1,
            }
        }
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct TimerScheduleRequest {
        pub profile_ref: String,
        pub key: TimerKey,
        pub domain: super::super::TimeDomain,
        pub deadline_ticks: u64,
        pub kind: TimerKind,
        pub ordering_key: u64,
        pub coalescing: TimerCoalescingPolicy,
        pub lateness: TimerLatenessPolicy,
        pub overload: TimerOverloadPolicy,
        pub resource_charge: TimerResourceCharge,
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct TimerScheduleContext {
        pub active_generation: u64,
        pub active_timer_slots: u64,
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct DueTimerQuery {
        pub active_generation: u64,
        pub now_ticks: u64,
        pub maximum: u64,
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimerPhase {
    Scheduled,
    Cancelled,
    Completed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TimerState {
    pub profile_ref: String,
    pub key: TimerKey,
    pub domain: super::TimeDomain,
    pub next_deadline_ticks: u64,
    pub kind: TimerKind,
    pub ordering_key: u64,
    pub coalescing: TimerCoalescingPolicy,
    pub lateness: TimerLatenessPolicy,
    pub overload: TimerOverloadPolicy,
    pub resource_charge: TimerResourceCharge,
    pub phase: TimerPhase,
    pub fire_count: u64,
    pub skipped_count: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimerAction {
    NotDue,
    Deliver,
    Coalesced,
    DroppedLate,
    DroppedOverload,
    Backpressure,
    RetainedOverload,
    Cancelled,
    DiscardedStaleGeneration,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TimerTransition {
    pub next: TimerState,
    pub action: TimerAction,
    pub delivery_count: u64,
    pub skipped_count: u64,
    pub lateness_ticks: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TimerError {
    MalformedServiceId(String),
    ZeroGeneration,
    StaleGeneration { expected: u64, actual: u64 },
    ProfileMismatch,
    UnsupportedDomain(super::TimeDomain),
    TimerLimitExceeded { active: u64, maximum: u64 },
    InvalidPeriod,
    InvalidCatchUpBound,
    InvalidResourceCharge,
    TerminalTimer(TimerPhase),
    Overflow,
}

// r[impl molten.fabric_time.timers]
pub fn schedule_timer(
    profile: &super::AdmittedTimeProfile,
    context: TimerScheduleContext,
    request: &TimerScheduleRequest,
) -> Result<TimerState, TimerError> {
    if !super::valid_time_id(&request.key.service_id) {
        return Err(TimerError::MalformedServiceId(request.key.service_id.clone()));
    }
    if request.key.generation == 0 {
        return Err(TimerError::ZeroGeneration);
    }
    ensure_generation(crate::shared::GenerationCheck {
        expected: context.active_generation,
        actual: request.key.generation,
    })?;
    if request.profile_ref != profile.profile_ref {
        return Err(TimerError::ProfileMismatch);
    }
    if !profile.supported_domains.contains(&request.domain) {
        return Err(TimerError::UnsupportedDomain(request.domain));
    }
    if request.resource_charge.timer_slots == 0 || request.resource_charge.delivery_queue_units == 0 {
        return Err(TimerError::InvalidResourceCharge);
    }
    let charged = context
        .active_timer_slots
        .checked_add(request.resource_charge.timer_slots)
        .ok_or(TimerError::Overflow)?;
    if charged > profile.max_timers {
        return Err(TimerError::TimerLimitExceeded {
            active: charged,
            maximum: profile.max_timers,
        });
    }
    if matches!(request.kind, TimerKind::Periodic { period_ticks: 0 }) {
        return Err(TimerError::InvalidPeriod);
    }
    if matches!(request.coalescing, TimerCoalescingPolicy::DeliverEach { max_catch_up: 0 }) {
        return Err(TimerError::InvalidCatchUpBound);
    }
    debug_assert!(charged <= profile.max_timers);
    debug_assert_eq!(request.key.generation, context.active_generation);
    Ok(TimerState {
        profile_ref: request.profile_ref.clone(),
        key: request.key.clone(),
        domain: request.domain,
        next_deadline_ticks: request.deadline_ticks,
        kind: request.kind,
        ordering_key: request.ordering_key,
        coalescing: request.coalescing,
        lateness: request.lateness,
        overload: request.overload,
        resource_charge: request.resource_charge,
        phase: TimerPhase::Scheduled,
        fire_count: 0,
        skipped_count: 0,
    })
}

pub fn cancel_timer(state: &TimerState, active_generation: u64) -> Result<TimerTransition, TimerError> {
    ensure_generation(crate::shared::GenerationCheck {
        expected: active_generation,
        actual: state.key.generation,
    })?;
    if state.phase != TimerPhase::Scheduled {
        return Err(TimerError::TerminalTimer(state.phase));
    }
    let mut next = state.clone();
    next.phase = TimerPhase::Cancelled;
    Ok(TimerTransition {
        next,
        action: TimerAction::Cancelled,
        delivery_count: 0,
        skipped_count: 0,
        lateness_ticks: 0,
    })
}

pub fn cleanup_generation(states: &[TimerState], generation: u64) -> Vec<TimerState> {
    states
        .iter()
        .map(|state| {
            let mut next = state.clone();
            if state.key.generation == generation && state.phase == TimerPhase::Scheduled {
                next.phase = TimerPhase::Cancelled;
            }
            next
        })
        .collect()
}

pub fn order_due_timers(states: &[TimerState], query: DueTimerQuery) -> Result<Vec<TimerKey>, TimerError> {
    let mut due: Vec<&TimerState> = states
        .iter()
        .filter(|state| {
            state.phase == TimerPhase::Scheduled
                && state.key.generation == query.active_generation
                && state.next_deadline_ticks <= query.now_ticks
        })
        .collect();
    due.sort_by(|left, right| {
        (left.next_deadline_ticks, left.ordering_key, &left.key).cmp(&(
            right.next_deadline_ticks,
            right.ordering_key,
            &right.key,
        ))
    });
    let maximum = usize::try_from(query.maximum).map_err(|_| TimerError::Overflow)?;
    due.truncate(maximum);
    debug_assert!(due.len() <= maximum);
    debug_assert!(due.iter().all(|state| state.next_deadline_ticks <= query.now_ticks));
    Ok(due.into_iter().map(|state| state.key.clone()).collect())
}

fn ensure_generation(check: crate::shared::GenerationCheck) -> Result<(), TimerError> {
    if check.expected != check.actual {
        return Err(TimerError::StaleGeneration {
            expected: check.expected,
            actual: check.actual,
        });
    }
    Ok(())
}

pub use spec::*;
