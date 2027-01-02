use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

mod audit;
mod basics;
mod leasing;
mod retrying;
mod scheduling;
mod seeding;

const BLAKE3_HEX_LEN: usize = 64;
const ACTIVE_GENERATION: u64 = 1;
const STALE_GENERATION: u64 = 2;
const PROFILE_LIMIT: u64 = 128;
const ENTROPY_TOTAL_LIMIT: u64 = 1_024;
const CONCURRENCY_LIMIT: u64 = 4;
const QUEUE_LIMIT: u64 = 8;
const FAIRNESS_TURNS: u64 = 3;
const DEADLINE_TICKS: u64 = 10;
const LATE_TICKS: u64 = 35;
const PERIOD_TICKS: u64 = 10;
const MAX_LATENESS: u64 = 100;
const THREE_PERIODS: u64 = 3;
const CHOICE_UPPER: u64 = 17;
const ENTROPY_BYTES: u64 = 16;
const SIMULATION_SEED: u64 = 42;
const FORWARD_JUMP_LIMIT: u64 = 20;
const WALL_START: u64 = 100;
const WALL_FORWARD_JUMP: u64 = 150;
const RETRY_BASE: u64 = 5;
const RETRY_MAX: u64 = 40;
const RETRY_ATTEMPTS: u64 = 4;
const RETRY_ATTEMPT: u64 = 2;
const RETRY_JITTER: u64 = 3;
const EXPECTED_RETRY_DELAY: u64 = 23;
const LEASE_EXPIRY: u64 = 20;
const FENCING_TOKEN: u64 = 8;
const PREVIOUS_FENCING_TOKEN: u64 = 7;
const FAIRNESS_PROBE_CHOICES: usize = 3;
const SECOND_TIMER_SEQUENCE: u64 = 2;
const HALF_DIVISOR: u64 = 2;
const AUDIT_RETRY_BASE: u64 = 2;
const AUDIT_SATURATION_ATTEMPT: u64 = 63;

fn reference(character: char) -> String {
    format!("blake3:{}", character.to_string().repeat(BLAKE3_HEX_LEN))
}

fn descriptor(kind: TimeProfileKind) -> TimeProfileDescriptor {
    let replay = match kind {
        TimeProfileKind::Live => SchedulerReplayPolicy::RecordedChoiceRequired,
        TimeProfileKind::DeterministicSimulation => SchedulerReplayPolicy::Deterministic,
    };
    TimeProfileDescriptor {
        schema: FABRIC_TIME_PROFILE_SCHEMA.to_string(),
        profile_id: "profile.test".to_string(),
        profile_ref: reference('a'),
        kind,
        supported_domains: REQUIRED_TIME_DOMAINS.to_vec(),
        max_span_ticks: PROFILE_LIMIT,
        max_uncertainty_ticks: PROFILE_LIMIT,
        max_timers: PROFILE_LIMIT,
        max_runnables: PROFILE_LIMIT,
        max_entropy_request_bytes: PROFILE_LIMIT,
        max_entropy_total_bytes: ENTROPY_TOTAL_LIMIT,
        max_scheduler_concurrency: CONCURRENCY_LIMIT,
        max_scheduler_queue_depth: QUEUE_LIMIT,
        fairness_bound_turns: Some(FAIRNESS_TURNS),
        scheduler_policy: scheduler_policy(replay),
        evidence_mode: TimeEvidenceMode::SelectedSemanticBoundaries,
        non_claims: REQUIRED_TIME_NON_CLAIMS.to_vec(),
    }
}

fn profile() -> AdmittedTimeProfile {
    admit_time_profile(&descriptor(TimeProfileKind::DeterministicSimulation)).expect("valid profile")
}

fn virtual_time(ticks: u64) -> TimeValue {
    TimeValue::Virtual(VirtualInstant {
        profile_ref: reference('a'),
        ticks,
    })
}

/// An active-generation retry request without supplied jitter.
fn retry_input<'a>(subject_id: &'a str, now: &'a TimeValue, attempt: u64, policy: RetryPolicy) -> RetryInput<'a> {
    RetryInput {
        active_generation: ACTIVE_GENERATION,
        subject_id,
        generation: ACTIVE_GENERATION,
        now,
        attempt,
        policy,
        entropy_jitter_ticks: None,
    }
}

fn timer_request(generation: u64, kind: TimerKind) -> TimerScheduleRequest {
    TimerScheduleRequest {
        profile_ref: reference('a'),
        key: TimerKey {
            service_id: "service.timer".to_string(),
            generation,
            sequence: 0,
        },
        domain: TimeDomain::Virtual,
        deadline_ticks: DEADLINE_TICKS,
        kind,
        ordering_key: 0,
        coalescing: TimerCoalescingPolicy::CoalesceLatest,
        lateness: TimerLatenessPolicy::DeliverWithin {
            max_lateness_ticks: MAX_LATENESS,
        },
        overload: TimerOverloadPolicy::RejectAndRetain,
        resource_charge: TimerResourceCharge::single_slot(),
    }
}

struct RunnableSpec<'a> {
    id: &'a str,
    generation: u64,
    occurrence_sequence: u64,
}

fn runnable(spec: RunnableSpec<'_>) -> RunnableKey {
    RunnableKey {
        service_id: "service.scheduler".to_string(),
        generation: spec.generation,
        runnable_id: spec.id.to_string(),
        occurrence_sequence: spec.occurrence_sequence,
    }
}

fn scheduler_policy(replay: SchedulerReplayPolicy) -> SchedulerPolicy {
    SchedulerPolicy {
        ordering: SchedulerOrdering::PriorityThenFifo,
        replay,
        overload: SchedulerOverloadPolicy::Reject,
    }
}

fn open_simulation_stream() -> EntropyStreamState {
    open_entropy_stream(&profile(), ACTIVE_GENERATION, &EntropyStreamRequest {
        profile_ref: reference('a'),
        stream_id: "stream.test".to_string(),
        purpose: "scheduler-choice".to_string(),
        capability_ref: reference('b'),
        generation: ACTIVE_GENERATION,
        mode: EntropyMode::DeterministicSimulation,
        explicit_simulation_seed: Some(SIMULATION_SEED),
        explicit_simulation_seed_ref: Some(reference('c')),
    })
    .expect("simulation stream")
}
