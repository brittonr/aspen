use super::*;

// r[verify molten.world_promotion.transaction]
#[test]
fn atomic_promotion_moves_head_and_commits_every_reservation() {
    let request = promotion_request();
    let mut state = test_state(&request);
    let mut current = Current { is_admitted: true };
    let mut receipts = receipts();
    let outcome = promote_world(&request, WorldPromotionPorts {
        current: &mut current,
        transaction: &mut state.store,
        receipts: &mut receipts,
    })
    .expect("atomic promotion");
    assert!(outcome.persistence.dispatch_eligible);
    assert_eq!(outcome.committed_reservations.len(), EXPECTED_RESERVATIONS);
    assert!(
        outcome
            .committed_reservations
            .iter()
            .all(|reservation| reservation.state == RolloutReleaseState::Committed)
    );
    let head = state.store.head_store_mut().read_head(&request.branch_id).expect("head read").expect("active head");
    assert_eq!(head, outcome.plan.after);
    assert_eq!(state.store.list_reservations().expect("reservations").len(), EXPECTED_RESERVATIONS);
    assert_eq!(receipts.count, 1);
    assert_eq!(receipts.events.borrow().last(), Some(&"receipt"));

    drop(state.store);
    let restarted = LocalWorldPromotionStore::open(&state.storage).expect("restarted store");
    assert_eq!(restarted.list_reservations().expect("restarted reservations").len(), EXPECTED_RESERVATIONS);
}

// r[verify molten.world_promotion.dispatch]
#[test]
fn dispatch_records_attempt_before_effect_and_denial_never_calls_adapter() {
    let request = promotion_request();
    let mut state = test_state(&request);
    let mut current = Current { is_admitted: true };
    let mut promotion_receipts = receipts();
    let promoted = promote_world(&request, WorldPromotionPorts {
        current: &mut current,
        transaction: &mut state.store,
        receipts: &mut promotion_receipts,
    })
    .expect("promotion");
    let reservation = promoted.committed_reservations[0].clone();
    let actual_attempt = super::identity::expected_initial_attempt(&reservation);
    let mut admission = Admission {
        facts: dispatch_facts(),
    };
    let mut dispatcher = Dispatcher {
        calls: 0,
        observation: RolloutAttemptObservation::Succeeded(
            WorldReleaseObservationRef::new(reference("dispatch-success")).expect("observation ref"),
        ),
    };
    let mut dispatch_receipts = receipts();
    let dispatched =
        dispatch_world_reservation(&promoted.plan, &reservation.reservation_ref, &actual_attempt, WorldDispatchPorts {
            transaction: &mut state.store,
            admission: &mut admission,
            dispatcher: &mut dispatcher,
            receipts: &mut dispatch_receipts,
        })
        .expect("dispatch");
    assert_eq!(dispatched.decision, WorldDispatchDecision::Dispatched);
    assert_eq!(dispatcher.calls, 1);
    assert_eq!(dispatched.attempt.as_ref().expect("attempt").state, RolloutReleaseState::Observed);
    assert!(state.store.read_attempt(&actual_attempt).expect("attempt read").is_some());

    let second_request = super::identity::promotion_request_for_branch("release-two");
    let mut second_state = test_state(&second_request);
    let mut second_current = Current { is_admitted: true };
    let mut second_promotion_receipts = receipts();
    let second = promote_world(&second_request, WorldPromotionPorts {
        current: &mut second_current,
        transaction: &mut second_state.store,
        receipts: &mut second_promotion_receipts,
    })
    .expect("second promotion");
    let second_reservation = second.committed_reservations[0].clone();
    let mut denied_facts = dispatch_facts();
    denied_facts.capability_admitted = false;
    let mut denied_admission = Admission { facts: denied_facts };
    let mut denied_dispatcher = Dispatcher {
        calls: 0,
        observation: RolloutAttemptObservation::Unknown,
    };
    let mut denied_receipts = receipts();
    let blocked = dispatch_world_reservation(
        &second.plan,
        &second_reservation.reservation_ref,
        &super::identity::expected_initial_attempt(&second_reservation),
        WorldDispatchPorts {
            transaction: &mut second_state.store,
            admission: &mut denied_admission,
            dispatcher: &mut denied_dispatcher,
            receipts: &mut denied_receipts,
        },
    )
    .expect("blocked dispatch");
    assert_eq!(blocked.decision, WorldDispatchDecision::Blocked);
    assert_eq!(denied_dispatcher.calls, 0);
    assert_eq!(blocked.reservation.state, RolloutReleaseState::Blocked);
}

// r[verify molten.world_promotion.reconciliation]
#[test]
fn unknown_commit_uses_readback_before_reporting_dispatch_eligibility() {
    let request = promotion_request();
    let mut current = Current { is_admitted: true };
    let mut transaction = UnknownTransaction {
        readback_calls: std::cell::Cell::new(0),
    };
    let mut receipt_port = receipts();
    let outcome = promote_world(&request, WorldPromotionPorts {
        current: &mut current,
        transaction: &mut transaction,
        receipts: &mut receipt_port,
    })
    .expect("readback reconciliation");
    assert_eq!(transaction.readback_calls.get(), 1);
    assert!(outcome.persistence.dispatch_eligible);
    assert_eq!(receipt_port.count, 1);
}
