use super::*;

// r[verify molten.compute_capacity.uncertainty_release]
#[test]
fn compute_capacity_abort_requires_definitive_no_effect_on_intent() {
    let state = reserved(
        &two_hosts(),
        &input(TestRequest {
            host: "host-a",
            operation: "op",
            memory: "device-memory",
            amount: 80,
        }),
    );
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
    assert_eq!(
        charged(&aborted.state, admission::PoolKey {
            host_id: "host-a",
            pool_id: "device-memory",
        }),
        Some(0)
    );
    assert!(aborted.state.allocations.is_empty());
    assert_eq!(abort_unstarted_intent(&aborted.state, &owner("op"), NoEffectProof::ExplicitNoEffect).issue, None);
    assert_eq!(
        reserve(
            &aborted.state,
            &input(TestRequest {
                host: "host-a",
                operation: "op",
                memory: "device-memory",
                amount: 80,
            })
        )
        .decision,
        ReservationOutcome::Rejected(CapacityIssue::WrongOwner)
    );
    assert!(matches!(
        reserve(
            &aborted.state,
            &input(TestRequest {
                host: "host-a",
                operation: "fresh",
                memory: "device-memory",
                amount: 80,
            })
        )
        .decision,
        ReservationOutcome::Reserved { .. }
    ));
}
