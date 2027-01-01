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
        let state = reserved(&two_hosts(), &input("host-a", "op", "device-memory", 80));
        let uncertain = lifecycle(&state, &owner("op"), event);
        assert_eq!(uncertain.state.allocations["op"].status, ReservationStatus::Quarantined);
        assert_eq!(charged(&uncertain.state, "host-a", "device-memory"), Some(80));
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
        assert_eq!(charged(&released.state, "host-a", "device-memory"), Some(0));
    }
}

// r[verify molten.compute_capacity.reservation_authority]
// r[verify molten.compute_capacity.uncertainty_release]
#[test]
fn compute_capacity_replacement_cannot_replay_or_release_old_claim() {
    let state = reserved(&two_hosts(), &input("host-a", "op", "device-memory", 30));
    let mut changed = input("host-a", "op", "device-memory", 31);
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
    let mut successor = input("host-a", "successor", "device-memory", 70);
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
    let state = reserved(&two_hosts(), &input("host-a", "op", "device-memory", 20));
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
    assert_eq!(charged(&committed.state, "host-a", "device-memory"), Some(20));
}

// r[verify molten.compute_capacity.reservation_authority]
// r[verify molten.compute_capacity.uncertainty_release]
#[test]
fn compute_capacity_released_records_have_bounded_retirement_horizon() {
    let mut state = two_hosts();
    for index in 0..(MAX_ITEMS + 2) {
        let id = format!("operation-{index}");
        let request = input("host-a", &id, "device-memory", 1);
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
        reserve(&state, &input("host-a", latest, "device-memory", 1)).decision,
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
    state = reserved(&state, &input("host-a", "operation-0", "device-memory", 1));
    assert_eq!(state.allocations.len(), 1);
}

// r[verify molten.compute_capacity.uncertainty_release]
#[test]
fn compute_capacity_abort_requires_definitive_no_effect_on_intent() {
    let state = reserved(&two_hosts(), &input("host-a", "op", "device-memory", 80));
    let uncertain = abort_unstarted_intent(&state, &owner("op"), NoEffectProof::Unproven);
    assert_eq!(uncertain.issue, Some(CapacityIssue::UncertainRelease));
    assert_eq!(uncertain.state, state);
    let mut wrong = owner("op");
    wrong.consumer_id = "wrong".into();
    assert_eq!(
        abort_unstarted_intent(&state, &wrong, NoEffectProof::ExplicitNoEffect).issue,
        Some(CapacityIssue::WrongOwner)
    );
    let quarantined = lifecycle(&state, &owner("op"), LifecycleEvent::Timeout).state;
    assert_eq!(
        abort_unstarted_intent(&quarantined, &owner("op"), NoEffectProof::ExplicitNoEffect).issue,
        Some(CapacityIssue::UncertainRelease)
    );
    let active = acknowledge_activation(&state, &owner("op"), &ActivationEvidence {
        allocation_id: "op".into(),
        owner_generation: 1,
        backend_ref: "started".into(),
        is_active: true,
        enforcement: EnforcementStrength::BackendAcknowledged,
    })
    .state;
    assert_eq!(
        abort_unstarted_intent(&active, &owner("op"), NoEffectProof::ExplicitNoEffect).issue,
        Some(CapacityIssue::UncertainRelease)
    );
    let aborted = abort_unstarted_intent(&state, &owner("op"), NoEffectProof::ExplicitNoEffect);
    assert_eq!(aborted.issue, None);
    assert_eq!(aborted.effects, vec![EffectIntent::PersistRelease("op".into())]);
    assert_eq!(charged(&aborted.state, "host-a", "device-memory"), Some(0));
    assert!(aborted.state.allocations.is_empty());
    assert_eq!(abort_unstarted_intent(&aborted.state, &owner("op"), NoEffectProof::ExplicitNoEffect).issue, None);
    assert_eq!(
        reserve(&aborted.state, &input("host-a", "op", "device-memory", 80)).decision,
        ReservationOutcome::Rejected(CapacityIssue::WrongOwner)
    );
    assert!(matches!(
        reserve(&aborted.state, &input("host-a", "fresh", "device-memory", 80)).decision,
        ReservationOutcome::Reserved { .. }
    ));
}
