use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

#[test]
fn admits_complete_profile_and_canonicalizes_sets() {
    let admitted = profile();
    assert_eq!(admitted.supported_domains, REQUIRED_TIME_DOMAINS);
    assert_eq!(admitted.non_claims, REQUIRED_TIME_NON_CLAIMS);
}

#[test]
fn rejects_incomplete_profile_and_hard_limit() {
    let mut invalid = descriptor(TimeProfileKind::Live);
    invalid.supported_domains.pop();
    invalid.non_claims.pop();
    invalid.max_timers = u64::MAX;
    let issues = admit_time_profile(&invalid).expect_err("incomplete profile must fail");
    assert!(issues.iter().any(|issue| matches!(issue, TimeProfileIssue::MissingDomain(_))));
    assert!(issues.iter().any(|issue| matches!(issue, TimeProfileIssue::MissingNonClaim(_))));
    assert!(issues.iter().any(|issue| matches!(issue, TimeProfileIssue::HardLimitExceeded {
        field: "max-timers",
        ..
    })));
}

#[test]
fn time_arithmetic_is_domain_typed_and_checked() {
    let profile = profile();
    let duration = CheckedDuration {
        profile_ref: profile.profile_ref.clone(),
        domain: TimeDomain::Virtual,
        ticks: DEADLINE_TICKS,
    };
    assert_eq!(
        checked_add_duration(&profile, &virtual_time(DEADLINE_TICKS), &duration)
            .expect("checked add")
            .ticks(),
        DEADLINE_TICKS + DEADLINE_TICKS
    );
    let logical = TimeValue::Logical(LogicalEventTime {
        profile_ref: profile.profile_ref.clone(),
        position: DEADLINE_TICKS,
    });
    assert!(matches!(
        compare_time_values(&profile, &virtual_time(DEADLINE_TICKS), &logical),
        Err(TimeArithmeticError::DomainMismatch { .. })
    ));
    let maximum = virtual_time(u64::MAX);
    assert_eq!(checked_add_duration(&profile, &maximum, &duration), Err(TimeArithmeticError::Overflow));
}

#[test]
fn explicit_conversion_requires_evidence_and_target_profile() {
    let source = profile();
    let mut target_descriptor = descriptor(TimeProfileKind::Live);
    target_descriptor.profile_id = "profile.target".to_string();
    target_descriptor.profile_ref = reference('c');
    let target = admit_time_profile(&target_descriptor).expect("target profile");
    let conversion = ExplicitTimeConversion {
        source_profile_ref: source.profile_ref.clone(),
        target_profile_ref: target.profile_ref.clone(),
        source_domain: TimeDomain::Virtual,
        target_domain: TimeDomain::Monotonic,
        signed_delta_ticks: i128::from(DEADLINE_TICKS),
        uncertainty_ticks: 0,
        target_observation_sequence: 0,
        conversion_evidence_ref: reference('d'),
    };
    let converted =
        convert_time_value(&source, &target, &virtual_time(DEADLINE_TICKS), &conversion).expect("explicit conversion");
    assert_eq!(converted.domain(), TimeDomain::Monotonic);
    assert_eq!(converted.ticks(), DEADLINE_TICKS + DEADLINE_TICKS);

    let mut malformed = conversion;
    malformed.conversion_evidence_ref = "transport-name".to_string();
    assert!(matches!(
        convert_time_value(&source, &target, &virtual_time(0), &malformed),
        Err(TimeArithmeticError::MalformedConversionEvidence(_))
    ));
}

#[test]
fn wall_clock_anomalies_are_explicit() {
    let previous = WallClockObservation {
        profile_ref: reference('a'),
        unix_nanos: WALL_START,
        uncertainty_nanos: 0,
        observation_sequence: 1,
    };
    let observed = WallClockObservation {
        observation_sequence: STALE_GENERATION,
        unix_nanos: WALL_FORWARD_JUMP,
        ..previous.clone()
    };
    let decision = classify_wall_clock_observation(&previous, &observed, WallClockAnomalyPolicy {
        max_forward_jump_nanos: FORWARD_JUMP_LIMIT,
        max_uncertainty_nanos: PROFILE_LIMIT,
    })
    .expect("classify jump");
    assert_eq!(decision.kind, WallClockAnomalyKind::ForwardJump);

    let duplicate = WallClockObservation {
        observation_sequence: previous.observation_sequence,
        ..observed
    };
    assert_eq!(
        classify_wall_clock_observation(&previous, &duplicate, WallClockAnomalyPolicy {
            max_forward_jump_nanos: FORWARD_JUMP_LIMIT,
            max_uncertainty_nanos: PROFILE_LIMIT,
        },),
        Err(TimeArithmeticError::NonIncreasingSequence)
    );
}

#[test]
fn one_shot_timer_fires_once_and_rejects_duplicate_poll() {
    let context = TimerScheduleContext {
        active_generation: ACTIVE_GENERATION,
        active_timer_slots: 0,
    };
    let state =
        schedule_timer(&profile(), context, &timer_request(ACTIVE_GENERATION, TimerKind::OneShot)).expect("schedule");
    let poll = TimerPollInput {
        active_generation: ACTIVE_GENERATION,
        now_ticks: DEADLINE_TICKS,
        delivery_slots: 1,
    };
    let fired = poll_timer(&state, poll).expect("fire");
    assert_eq!(fired.action, TimerAction::Deliver);
    assert_eq!(fired.next.phase, TimerPhase::Completed);
    assert!(matches!(poll_timer(&fired.next, poll), Err(TimerError::TerminalTimer(TimerPhase::Completed))));
}

#[test]
fn periodic_timer_coalesces_and_advances_past_observation() {
    let state = schedule_timer(
        &profile(),
        TimerScheduleContext {
            active_generation: ACTIVE_GENERATION,
            active_timer_slots: 0,
        },
        &timer_request(ACTIVE_GENERATION, TimerKind::Periodic {
            period_ticks: PERIOD_TICKS,
        }),
    )
    .expect("schedule periodic");
    let fired = poll_timer(&state, TimerPollInput {
        active_generation: ACTIVE_GENERATION,
        now_ticks: LATE_TICKS,
        delivery_slots: 1,
    })
    .expect("poll");
    assert_eq!(fired.delivery_count, 1);
    assert_eq!(fired.skipped_count, THREE_PERIODS - 1);
    assert!(fired.next.next_deadline_ticks > LATE_TICKS);
}

#[test]
fn timer_lateness_policy_records_drop_without_delivery() {
    let mut request = timer_request(ACTIVE_GENERATION, TimerKind::OneShot);
    request.lateness = TimerLatenessPolicy::DeliverWithin { max_lateness_ticks: 0 };
    let state = schedule_timer(
        &profile(),
        TimerScheduleContext {
            active_generation: ACTIVE_GENERATION,
            active_timer_slots: 0,
        },
        &request,
    )
    .expect("schedule late timer");
    let late_observation = DEADLINE_TICKS + 1;
    let dropped = poll_timer(&state, TimerPollInput {
        active_generation: ACTIVE_GENERATION,
        now_ticks: late_observation,
        delivery_slots: 1,
    })
    .expect("drop late timer");
    assert_eq!(dropped.action, TimerAction::DroppedLate);
    assert_eq!(dropped.delivery_count, 0);
    assert_eq!(dropped.next.phase, TimerPhase::Completed);
}

#[test]
fn timers_fence_generations_cancel_and_report_overload() {
    let state = schedule_timer(
        &profile(),
        TimerScheduleContext {
            active_generation: ACTIVE_GENERATION,
            active_timer_slots: 0,
        },
        &timer_request(ACTIVE_GENERATION, TimerKind::OneShot),
    )
    .expect("schedule");
    let stale = poll_timer(&state, TimerPollInput {
        active_generation: STALE_GENERATION,
        now_ticks: DEADLINE_TICKS,
        delivery_slots: 1,
    })
    .expect("stale is discarded");
    assert_eq!(stale.action, TimerAction::DiscardedStaleGeneration);
    let overloaded = poll_timer(&state, TimerPollInput {
        active_generation: ACTIVE_GENERATION,
        now_ticks: DEADLINE_TICKS,
        delivery_slots: 0,
    })
    .expect("overload");
    assert_eq!(overloaded.action, TimerAction::RetainedOverload);
    let cancelled = cancel_timer(&state, ACTIVE_GENERATION).expect("cancel");
    assert_eq!(cancelled.next.phase, TimerPhase::Cancelled);
    assert!(cancel_timer(&cancelled.next, ACTIVE_GENERATION).is_err());
}

#[test]
fn simultaneous_timers_are_stably_ordered_and_retired_generations_are_cleaned() {
    let profile = profile();
    let first = schedule_timer(
        &profile,
        TimerScheduleContext {
            active_generation: ACTIVE_GENERATION,
            active_timer_slots: 0,
        },
        &timer_request(ACTIVE_GENERATION, TimerKind::OneShot),
    )
    .expect("first timer");
    let mut second_request = timer_request(ACTIVE_GENERATION, TimerKind::OneShot);
    second_request.key.sequence = SECOND_TIMER_SEQUENCE;
    second_request.ordering_key = 1;
    let second = schedule_timer(
        &profile,
        TimerScheduleContext {
            active_generation: ACTIVE_GENERATION,
            active_timer_slots: 1,
        },
        &second_request,
    )
    .expect("second timer");
    let ordered = order_due_timers(&[second.clone(), first.clone()], DueTimerQuery {
        active_generation: ACTIVE_GENERATION,
        now_ticks: DEADLINE_TICKS,
        maximum: PROFILE_LIMIT,
    })
    .expect("order due timers");
    assert_eq!(ordered, vec![first.key.clone(), second.key.clone()]);
    let cleaned = cleanup_generation(&[first, second], ACTIVE_GENERATION);
    assert!(cleaned.iter().all(|timer| timer.phase == TimerPhase::Cancelled));
}

#[test]
fn timer_admission_is_resource_bounded() {
    let empty_context = TimerScheduleContext {
        active_generation: ACTIVE_GENERATION,
        active_timer_slots: 0,
    };
    assert!(matches!(
        schedule_timer(
            &profile(),
            TimerScheduleContext {
                active_generation: ACTIVE_GENERATION,
                active_timer_slots: PROFILE_LIMIT,
            },
            &timer_request(ACTIVE_GENERATION, TimerKind::OneShot),
        ),
        Err(TimerError::TimerLimitExceeded { .. })
    ));
    let mut invalid = timer_request(ACTIVE_GENERATION, TimerKind::Periodic { period_ticks: 0 });
    invalid.coalescing = TimerCoalescingPolicy::DeliverEach { max_catch_up: 0 };
    assert_eq!(schedule_timer(&profile(), empty_context, &invalid), Err(TimerError::InvalidPeriod));
    invalid.kind = TimerKind::OneShot;
    invalid.coalescing = TimerCoalescingPolicy::CoalesceLatest;
    invalid.resource_charge.timer_slots = 0;
    assert_eq!(schedule_timer(&profile(), empty_context, &invalid), Err(TimerError::InvalidResourceCharge));
}
