//! Stale-reservation release, duplicate release, and enforcement-digest regressions.

use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

// r[verify molten.fabric_time.reservation_stale_release_and_worker_conservation]
#[test]
fn delayed_enforcement_releases_a_stale_reservation_and_restores_worker_capacity() {
    let initial = state();
    for enforcement in [
        EnforcementFact::ObservedStop {
            observation_ref: reference("delayed-stop"),
        },
        EnforcementFact::FencingTakeover {
            authority_ref: reference("delayed-takeover"),
        },
    ] {
        let committed = apply_reservation(&initial, &request("job-a", ResourceRequirements { units: 2, bytes: 2_048 }))
            .expect("reservation");
        let reservation = committed.reservation.clone().expect("committed record");
        assert_eq!(worker(&committed.next, &reservation.worker_id).units, 0, "worker fully reserved");
        let stale = expire_reservation(&committed.next, &expiry("job-a", None)).expect("stale expiry");
        assert_eq!(stale.outcome, ExpiryOutcome::StaleCapacityRetained);
        assert_eq!(stale.next.reservations[0].state, ReservationState::Stale);

        let released = expire_reservation(&stale.next, &expiry("job-a", Some(enforcement))).expect("delayed release");
        assert_eq!(released.outcome, ExpiryOutcome::Released);
        assert_eq!(released.next.reservations[0].state, ReservationState::Released);
        assert_eq!(released.next.pool, initial.pool, "pool returns to its pre-reservation level");
        assert_eq!(released.next.workers, initial.workers, "worker returns to its pre-reservation level");
        assert_eq!(reservation_status(&released.next).shortfall_units, 0);
    }
}

// r[verify molten.fabric_time.reservation_stale_release_and_worker_conservation]
#[test]
fn stale_reservation_without_enforcement_keeps_capacity_and_stays_releasable() {
    let committed = apply_reservation(&state(), &request("job-a", ResourceRequirements { units: 2, bytes: 2_048 }))
        .expect("reservation");
    let stale = expire_reservation(&committed.next, &expiry("job-a", None)).expect("stale expiry");
    let repeated = expire_reservation(&stale.next, &expiry("job-a", None)).expect("repeated stale expiry");
    assert_eq!(repeated.outcome, ExpiryOutcome::StaleCapacityRetained);
    assert_eq!(repeated.next, stale.next, "an unadmitted repeat changes nothing");
    let unadmitted = expire_reservation(
        &stale.next,
        &expiry(
            "job-a",
            Some(EnforcementFact::ObservedStop {
                observation_ref: "not-a-ref".to_string(),
            }),
        ),
    )
    .expect("unadmitted fact");
    assert_eq!(unadmitted.outcome, ExpiryOutcome::StaleCapacityRetained);
    assert_eq!(unadmitted.next.pool.reserved_units, 2);
    assert_eq!(worker(&unadmitted.next, "worker-a").units, 0);
}

// r[verify molten.fabric_time.reservation_stale_release_and_worker_conservation]
#[test]
fn released_reservation_denies_duplicate_release_without_double_credit() {
    let committed = apply_reservation(&state(), &request("job-a", ResourceRequirements { units: 2, bytes: 2_048 }))
        .expect("reservation");
    let released =
        expire_reservation(&committed.next, &expiry("job-a", Some(EnforcementFact::NonExternalWork))).expect("release");
    for enforcement in [
        None,
        Some(EnforcementFact::NonExternalWork),
        Some(EnforcementFact::ObservedStop {
            observation_ref: reference("duplicate-stop"),
        }),
    ] {
        assert_eq!(
            expire_reservation(&released.next, &expiry("job-a", enforcement)),
            Err(ExpiryIssue::AlreadyReleased("job-a".to_string()))
        );
    }
    assert_eq!(released.next.workers, workers(), "worker credited exactly once");
    assert_eq!(released.next.pool.reserved_units, 0);
    assert_eq!(
        expire_reservation(&released.next, &expiry("job-missing", None)),
        Err(ExpiryIssue::UnknownJob("job-missing".to_string()))
    );
}

// r[verify molten.fabric_time.reservation_stale_release_and_worker_conservation]
#[test]
fn worker_capacity_is_conserved_across_allocate_release_cycles() {
    const CYCLES: usize = 8;
    let mut current = state();
    for cycle in 0..CYCLES {
        for slot in ["a", "b"] {
            let job = format!("job-{cycle}-{slot}");
            let committed =
                apply_reservation(&current, &request(&job, ResourceRequirements { units: 2, bytes: 2_048 }))
                    .expect("reservation");
            assert_eq!(committed.outcome, ReservationOutcome::Committed, "cycle {cycle} slot {slot}: {committed:?}");
            current = committed.next;
        }
        assert!(current.workers.iter().all(|worker| worker.units == 0 && worker.bytes == 0));
        for slot in ["a", "b"] {
            let job = format!("job-{cycle}-{slot}");
            let stale = expire_reservation(&current, &expiry(&job, None)).expect("stale");
            let released = expire_reservation(
                &stale.next,
                &expiry(
                    &job,
                    Some(EnforcementFact::FencingTakeover {
                        authority_ref: reference(&job),
                    }),
                ),
            )
            .expect("release");
            current = released.next;
        }
        assert_eq!(current.workers, workers(), "cycle {cycle} restores every worker");
        assert_eq!(current.pool.reserved_units, 0);
        assert_eq!(current.pool.allocated_bytes, 0);
    }
}

// r[verify molten.runtime_spine.canonical_preserves_identity_and_embedded_scan]
#[test]
fn uppercase_enforcement_digest_is_not_an_admitted_termination_fact() {
    let lowercase = reference("takeover");
    let uppercase = format!("blake3:{}", lowercase.trim_start_matches("blake3:").to_ascii_uppercase());
    assert_ne!(uppercase, lowercase, "fixture digest must contain hex letters");
    assert!(super::super::super::valid_time_ref(&lowercase));
    assert!(!super::super::super::valid_time_ref(&uppercase));

    let committed = apply_reservation(&state(), &request("job-a", ResourceRequirements { units: 2, bytes: 2_048 }))
        .expect("reservation");
    let expired = expire_reservation(&committed.next, &ReservationExpiry {
        job_id: "job-a".to_string(),
        enforcement: Some(EnforcementFact::FencingTakeover {
            authority_ref: uppercase,
        }),
    })
    .expect("uppercase enforcement fact keeps capacity counted");
    assert_eq!(expired.outcome, ExpiryOutcome::StaleCapacityRetained);
    assert_eq!(expired.next.pool.reserved_units, 2);
}
