use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

// r[verify molten.compute_capacity.uncertainty_release]
// r[verify molten.compute_capacity.readback]
#[test]
fn compute_capacity_uncertainty_and_release_evidence() {
    for event in [
        LifecycleEvent::Drain,
        LifecycleEvent::Cancel,
        LifecycleEvent::Timeout,
        LifecycleEvent::LostStopAcknowledgement,
        LifecycleEvent::BackendDisappeared,
    ] {
        let state = reserved(
            &two_hosts(),
            &input(TestRequest {
                host: "host-a",
                operation: "op",
                memory: "device-memory",
                amount: 80,
            }),
        );
        let uncertain = lifecycle(&state, &owner("op"), event);
        assert_eq!(uncertain.state.allocations["op"].status, ReservationStatus::Quarantined);
        assert_eq!(
            charged(&uncertain.state, admission::PoolKey {
                host_id: "host-a",
                pool_id: "device-memory"
            }),
            Some(80)
        );
        assert_eq!(
            release(&uncertain.state, &ReleaseInput {
                owner: owner("op"),
                backend_evidence: None
            })
            .issue,
            Some(CapacityIssue::UncertainRelease)
        );
        let readback = inspect(&uncertain.state, "host-a", 20).unwrap();
        assert!(readback.is_fresh);
        assert_eq!(readback.qualification_refs, vec!["qualified-profile"]);
        assert!(readback.allocations[0].is_logically_fenced);
        assert_eq!(readback.allocations[0].enforcement, EnforcementStrength::LogicalFenceOnly);
        let mut wrong = owner("op");
        wrong.owner_generation = 0;
        assert_eq!(
            release(&uncertain.state, &ReleaseInput {
                owner: wrong,
                backend_evidence: Some(evidence("op"))
            })
            .issue,
            Some(CapacityIssue::WrongOwner)
        );
        let mut wrong_consumer = owner("op");
        wrong_consumer.consumer_id = "another".into();
        assert_eq!(
            release(&uncertain.state, &ReleaseInput {
                owner: wrong_consumer,
                backend_evidence: Some(evidence("op"))
            })
            .issue,
            Some(CapacityIssue::WrongOwner)
        );
        assert_eq!(
            release(&uncertain.state, &ReleaseInput {
                owner: owner("op"),
                backend_evidence: Some(BackendReleaseEvidence {
                    owner_generation: 0,
                    ..evidence("op")
                })
            })
            .issue,
            Some(CapacityIssue::UncertainRelease)
        );
        let released = release(&uncertain.state, &ReleaseInput {
            owner: owner("op"),
            backend_evidence: Some(evidence("op")),
        });
        assert_eq!(released.issue, None);
        assert!(!released.state.allocations.contains_key("op"));
        assert_eq!(released.state.retired_allocations.back().unwrap().status, ReservationStatus::Released);
        assert_eq!(
            charged(&released.state, admission::PoolKey {
                host_id: "host-a",
                pool_id: "device-memory"
            }),
            Some(0)
        );
    }
}

// r[verify molten.compute_capacity.reservation_authority]
// r[verify molten.compute_capacity.uncertainty_release]
#[test]
fn compute_capacity_replacement_cannot_replay_or_release_old_claim() {
    let state = reserved(
        &two_hosts(),
        &input(TestRequest {
            host: "host-a",
            operation: "op",
            memory: "device-memory",
            amount: 30,
        }),
    );
    let mut changed = input(TestRequest {
        host: "host-a",
        operation: "op",
        memory: "device-memory",
        amount: 31,
    });
    assert_eq!(reserve(&state, &changed).decision, ReservationOutcome::Rejected(CapacityIssue::WrongOwner));
    changed.claims[0].quantity = 30;
    changed.owner_generation = 2;
    assert_eq!(reserve(&state, &changed).decision, ReservationOutcome::Rejected(CapacityIssue::WrongOwner));
    let changed_owner = OwnerInput {
        allocation_id: "op".into(),
        consumer_id: "consumer-op".into(),
        owner_generation: 2,
    };
    let outcome = release(&state, &ReleaseInput {
        owner: changed_owner,
        backend_evidence: Some(evidence("op")),
    });
    assert_eq!(outcome.issue, Some(CapacityIssue::WrongOwner));
    assert_eq!(outcome.state, state);
    let mut next_offer = state.offers["host-a"].clone();
    next_offer.revision = 2;
    next_offer.host_incarnation = "host-2".into();
    next_offer.device_incarnation = "device-2".into();
    next_offer.observed_at = 21;
    let replaced = observe(&state, next_offer).unwrap();
    let mut successor = input(TestRequest {
        host: "host-a",
        operation: "successor",
        memory: "device-memory",
        amount: 70,
    });
    successor.host_incarnation = "host-2".into();
    successor.device_incarnation = "device-2".into();
    successor.offer_revision = 2;
    successor.now = 22;
    successor.owner_generation = 2;
    assert_eq!(eligibility(&replaced, &successor), Eligibility::Rejected(CapacityIssue::InsufficientCapacity));
}

// r[verify molten.compute_capacity.reservation_authority]
#[test]
fn compute_capacity_activation_requires_backend_evidence() {
    let state = reserved(
        &two_hosts(),
        &input(TestRequest {
            host: "host-a",
            operation: "op",
            memory: "device-memory",
            amount: 20,
        }),
    );
    assert_eq!(state.allocations["op"].status, ReservationStatus::Intent);
    let proof = ActivationEvidence {
        allocation_id: "op".into(),
        owner_generation: 1,
        backend_ref: "backend-ack".into(),
        is_active: true,
        enforcement: EnforcementStrength::BackendAcknowledged,
    };
    let mut missing = proof.clone();
    missing.is_active = false;
    assert_eq!(
        acknowledge_activation(&state, &owner("op"), &missing).issue,
        Some(CapacityIssue::InsufficientEvidence)
    );
    let mut wrong = proof.clone();
    wrong.owner_generation = 2;
    assert_eq!(acknowledge_activation(&state, &owner("op"), &wrong).state, state);
    let mut wrong_owner = owner("op");
    wrong_owner.consumer_id = "different".into();
    assert_eq!(acknowledge_activation(&state, &wrong_owner, &proof).issue, Some(CapacityIssue::WrongOwner));
    let committed = acknowledge_activation(&state, &owner("op"), &proof);
    assert_eq!(committed.issue, None);
    assert_eq!(committed.state.allocations["op"].status, ReservationStatus::Active);
    assert_eq!(committed.state.allocations["op"].enforcement, EnforcementStrength::BackendAcknowledged);
    assert_eq!(committed.state.allocations["op"].activation_backend_ref.as_deref(), Some("backend-ack"));
    let replay = acknowledge_activation(&committed.state, &owner("op"), &proof);
    assert_eq!(replay.issue, None);
    assert!(replay.effects.is_empty());
    assert_eq!(replay.state, committed.state);
    for changed in [
        ActivationEvidence {
            backend_ref: "different-ack".into(),
            ..proof.clone()
        },
        ActivationEvidence {
            enforcement: EnforcementStrength::BackendFenced,
            ..proof.clone()
        },
        ActivationEvidence {
            is_active: false,
            ..proof.clone()
        },
        ActivationEvidence {
            owner_generation: 2,
            ..proof.clone()
        },
    ] {
        let denied = acknowledge_activation(&committed.state, &owner("op"), &changed);
        assert_eq!(denied.issue, Some(CapacityIssue::InsufficientEvidence));
        assert_eq!(denied.state, committed.state);
    }
    assert_eq!(
        charged(&committed.state, admission::PoolKey {
            host_id: "host-a",
            pool_id: "device-memory"
        }),
        Some(20)
    );
}

// r[verify molten.compute_capacity.reservation_authority]
// r[verify molten.compute_capacity.uncertainty_release]
#[test]
fn compute_capacity_released_records_have_bounded_retirement_horizon() {
    let mut state = two_hosts();
    for index in 0..(MAX_ITEMS + 2) {
        let id = format!("operation-{index}");
        let request = input(TestRequest {
            host: "host-a",
            operation: &id,
            memory: "device-memory",
            amount: 1,
        });
        state = reserved(&state, &request);
        let released = release(&state, &ReleaseInput {
            owner: owner(&id),
            backend_evidence: Some(evidence(&id)),
        });
        assert_eq!(released.issue, None);
        state = released.state;
        assert!(state.allocations.is_empty());
        assert!(state.retired_allocations.len() <= MAX_ITEMS);
    }
    assert_eq!(state.retired_allocations.len(), MAX_ITEMS);
    assert_eq!(state.retired_allocations.front().unwrap().id, "operation-2");
    let latest = "operation-129";
    assert_eq!(
        reserve(
            &state,
            &input(TestRequest {
                host: "host-a",
                operation: latest,
                memory: "device-memory",
                amount: 1
            })
        )
        .decision,
        ReservationOutcome::Rejected(CapacityIssue::WrongOwner)
    );
    let replay = release(&state, &ReleaseInput {
        owner: owner(latest),
        backend_evidence: None,
    });
    assert_eq!(replay.issue, None);
    assert!(replay.effects.is_empty());
    assert_eq!(replay.state, state);
    assert_eq!(lifecycle(&state, &owner(latest), LifecycleEvent::Cancel).issue, None);
    let mut changed_owner = owner(latest);
    changed_owner.owner_generation = 2;
    assert_eq!(
        release(&state, &ReleaseInput {
            owner: changed_owner,
            backend_evidence: None
        })
        .issue,
        Some(CapacityIssue::WrongOwner)
    );
    assert_eq!(
        release(&state, &ReleaseInput {
            owner: owner("operation-0"),
            backend_evidence: None
        })
        .issue,
        Some(CapacityIssue::WrongOwner)
    );
    // Once the FIFO horizon expires, the opaque ID is unknown and can be reused.
    state = reserved(
        &state,
        &input(TestRequest {
            host: "host-a",
            operation: "operation-0",
            memory: "device-memory",
            amount: 1,
        }),
    );
    assert_eq!(state.allocations.len(), 1);
}
