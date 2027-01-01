use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

#[test]
fn deadlines_respect_uncertainty_and_reject_wall_clock_domain() {
    let profile = profile();
    let deadline = Deadline {
        profile_ref: profile.profile_ref.clone(),
        subject_id: "deadline.test".to_string(),
        generation: ACTIVE_GENERATION,
        target: virtual_time(DEADLINE_TICKS),
        uncertainty_ticks: 1,
    };
    let decision = evaluate_deadline(&profile, ACTIVE_GENERATION, &deadline, &virtual_time(DEADLINE_TICKS))
        .expect("uncertain deadline");
    assert_eq!(decision.status, DeadlineStatus::IndeterminateWithinUncertainty);

    let wall_deadline = Deadline {
        target: TimeValue::Wall(WallClockObservation {
            profile_ref: profile.profile_ref.clone(),
            unix_nanos: DEADLINE_TICKS,
            uncertainty_nanos: 0,
            observation_sequence: 1,
        }),
        ..deadline
    };
    assert!(matches!(
        evaluate_deadline(&profile, ACTIVE_GENERATION, &wall_deadline, &wall_deadline.target,),
        Err(DeadlineLeaseError::UnsupportedDeadlineDomain(TimeDomain::WallClock))
    ));
}

#[test]
fn exclusive_lease_actions_require_fresh_fencing() {
    let profile = profile();
    let mut request = LeaseRequest {
        lease_id: "lease.test".to_string(),
        owner_id: "owner.test".to_string(),
        generation: ACTIVE_GENERATION,
        now: virtual_time(DEADLINE_TICKS),
        expires_at: virtual_time(LEASE_EXPIRY),
        uncertainty_ticks: 0,
        consistency: LeaseConsistency::LocalObservationOnly,
        action: LeaseAction::AcquireExclusive,
        fencing_token: None,
        previous_fencing_token: None,
    };
    let denied = evaluate_lease(&profile, ACTIVE_GENERATION, &request).expect("local deny");
    assert_eq!(denied.kind, LeaseDecisionKind::DeniedWithoutFencing);

    request.consistency = LeaseConsistency::FencedExclusive;
    request.fencing_token = Some(FENCING_TOKEN);
    request.previous_fencing_token = Some(PREVIOUS_FENCING_TOKEN);
    let allowed = evaluate_lease(&profile, ACTIVE_GENERATION, &request).expect("fenced allow");
    assert_eq!(allowed.kind, LeaseDecisionKind::ExclusiveActionAllowed);

    request.previous_fencing_token = Some(FENCING_TOKEN);
    let stale = evaluate_lease(&profile, ACTIVE_GENERATION, &request).expect("stale deny");
    assert_eq!(stale.kind, LeaseDecisionKind::DeniedStaleFencingToken);

    request.now = virtual_time(LEASE_EXPIRY);
    request.fencing_token = Some(FENCING_TOKEN + 1);
    let expired = evaluate_lease(&profile, ACTIVE_GENERATION, &request).expect("expired deny");
    assert_eq!(expired.kind, LeaseDecisionKind::DeniedExpired);
}

fn renew_request(
    consistency: LeaseConsistency,
    fencing_token: Option<u64>,
    previous_fencing_token: Option<u64>,
) -> LeaseRequest {
    LeaseRequest {
        lease_id: "lease.renew".to_string(),
        owner_id: "owner.renew".to_string(),
        generation: ACTIVE_GENERATION,
        now: virtual_time(DEADLINE_TICKS),
        expires_at: virtual_time(LEASE_EXPIRY),
        uncertainty_ticks: 0,
        consistency,
        action: LeaseAction::Renew,
        fencing_token,
        previous_fencing_token,
    }
}

// r[verify molten.fabric_time.batch_item_atomicity_and_fenced_renew]
#[test]
fn fenced_exclusive_renewal_requires_a_current_fencing_token() {
    let profile = profile();
    let renew = |fencing_token, previous_fencing_token| {
        evaluate_lease(
            &profile,
            ACTIVE_GENERATION,
            &renew_request(LeaseConsistency::FencedExclusive, fencing_token, previous_fencing_token),
        )
        .expect("renew decision")
        .kind
    };
    assert_eq!(renew(Some(FENCING_TOKEN), Some(FENCING_TOKEN)), LeaseDecisionKind::RenewalAllowed);
    assert_eq!(renew(Some(FENCING_TOKEN), Some(PREVIOUS_FENCING_TOKEN)), LeaseDecisionKind::RenewalAllowed);
    assert_eq!(renew(Some(PREVIOUS_FENCING_TOKEN), Some(FENCING_TOKEN)), LeaseDecisionKind::DeniedStaleFencingToken);
    assert_eq!(renew(None, Some(FENCING_TOKEN)), LeaseDecisionKind::DeniedWithoutFencing);
    assert_eq!(renew(Some(FENCING_TOKEN), None), LeaseDecisionKind::DeniedWithoutFencing);
    assert_eq!(renew(None, None), LeaseDecisionKind::DeniedWithoutFencing);

    let mut expired = renew_request(LeaseConsistency::FencedExclusive, Some(FENCING_TOKEN), Some(FENCING_TOKEN));
    expired.now = virtual_time(LEASE_EXPIRY);
    assert_eq!(
        evaluate_lease(&profile, ACTIVE_GENERATION, &expired).expect("expired renew").kind,
        LeaseDecisionKind::DeniedExpired
    );
}

// r[verify molten.fabric_time.batch_item_atomicity_and_fenced_renew]
#[test]
fn local_observation_renewal_cannot_claim_fencing() {
    let profile = profile();
    let local =
        evaluate_lease(&profile, ACTIVE_GENERATION, &renew_request(LeaseConsistency::LocalObservationOnly, None, None))
            .expect("local renew");
    assert_eq!(local.kind, LeaseDecisionKind::RenewalAllowed);
    for (fencing_token, previous_fencing_token) in [
        (Some(FENCING_TOKEN), None),
        (None, Some(FENCING_TOKEN)),
        (Some(PREVIOUS_FENCING_TOKEN), Some(FENCING_TOKEN)),
    ] {
        let denied = evaluate_lease(
            &profile,
            ACTIVE_GENERATION,
            &renew_request(LeaseConsistency::LocalObservationOnly, fencing_token, previous_fencing_token),
        )
        .expect("local fenced renew");
        assert_eq!(denied.kind, LeaseDecisionKind::DeniedWithoutFencing);
    }
}

fn fixed_retry_policy() -> RetryPolicy {
    RetryPolicy {
        maximum_attempts: RETRY_ATTEMPTS,
        base_backoff_ticks: RETRY_BASE,
        maximum_backoff_ticks: RETRY_MAX,
        backoff: RetryBackoff::Fixed,
        jitter: RetryJitter::None,
    }
}

// r[verify molten.fabric_time.retry_deadline_domain]
#[test]
fn retry_planning_denies_a_wall_clock_base_at_construction() {
    let profile = profile();
    let wall_now = TimeValue::Wall(WallClockObservation {
        profile_ref: profile.profile_ref.clone(),
        unix_nanos: WALL_START,
        uncertainty_nanos: 0,
        observation_sequence: 1,
    });
    assert_eq!(
        plan_retry(&profile, retry_input("retry.wall", &wall_now, 0, fixed_retry_policy())),
        Err(DeadlineLeaseError::UnsupportedDeadlineDomain(TimeDomain::WallClock))
    );
}

// r[verify molten.fabric_time.retry_deadline_domain]
#[test]
fn retry_planning_accepts_a_monotonic_base_and_keeps_its_domain() {
    let profile = profile();
    let monotonic_now = TimeValue::Monotonic(MonotonicInstant {
        profile_ref: profile.profile_ref.clone(),
        ticks: DEADLINE_TICKS,
    });
    let plan = plan_retry(&profile, retry_input("retry.monotonic", &monotonic_now, 0, fixed_retry_policy()))
        .expect("monotonic retry plan");
    assert_eq!(plan.deadline.target.domain(), TimeDomain::Monotonic);
    assert_eq!(plan.delay.domain, TimeDomain::Monotonic);
    assert_eq!(plan.deadline.target.ticks(), DEADLINE_TICKS + RETRY_BASE);
    let decision = evaluate_deadline(&profile, ACTIVE_GENERATION, &plan.deadline, &monotonic_now)
        .expect("planned deadline evaluates");
    assert_eq!(decision.status, DeadlineStatus::Pending);
}
