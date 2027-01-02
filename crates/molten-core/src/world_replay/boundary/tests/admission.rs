use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

// r[verify molten.world_replay_boundary.completeness]
// r[verify molten.world_replay_boundary.verification]
#[test]
fn a_complete_edge_is_admitted_and_bound_into_a_stable_plan() {
    let request = valid_request();
    let admission = admit(&request).expect("complete boundary");
    assert_eq!(admission, admit(&request).expect("stable admission"), "admission is stable");
    assert_eq!(
        (admission.deterministic_sources, admission.simulated_sources, admission.recorded_sources),
        (1, 2, 3),
        "every handling class is represented"
    );
    assert_eq!(admission.recorded_observations, 4);
    assert_eq!(admission.horizon, Some((second_step(&request), 1)));
    let send = &request.boundary.ledger.observations[2];
    assert_eq!(send.slot.source_id, SEND);
    assert_eq!(admission.sealed_effect_refs, vec![send.observation_ref.clone()], "the send is sealed");

    let plan = plan_playback(&request).expect("plan");
    assert_eq!(plan, plan_playback(&request).expect("stable plan"));
    assert_eq!(plan.inventory_ref, request.boundary.inventory.inventory_ref);
    assert_eq!(plan.ledger_ref, request.boundary.ledger.ledger_ref);
    let admit_position = plan
        .operations
        .iter()
        .position(|operation| operation.kind == PlaybackOperationKind::AdmitObservationBoundary)
        .expect("boundary admission operation");
    let execute_position = plan
        .operations
        .iter()
        .position(|operation| operation.kind == PlaybackOperationKind::ExecuteTransition)
        .expect("transition execution");
    assert!(admit_position < execute_position, "the boundary is admitted before any transition executes");
}

// r[verify molten.world_replay_boundary.inventory]
#[test]
fn an_unknown_source_or_an_omitted_inventory_row_blocks_playback() {
    let mut unknown = valid_request();
    with_ledger(&mut unknown, |ledger| {
        ledger.reached_sources.push("hostcall:subscribe".to_string());
        ledger.reached_sources.sort();
    });
    assert!(blockers(&unknown).contains(&PlaybackEdgeBlocker::UnknownSource("hostcall:subscribe".to_string())));

    let mut omitted = valid_request();
    with_inventory(&mut omitted, |inventory| inventory.sources.retain(|source| source.source_id != DELIVERY));
    assert!(blockers(&omitted).contains(&PlaybackEdgeBlocker::UnknownSource(DELIVERY.to_string())));

    let mut unsupported = valid_request();
    with_ledger(&mut unsupported, |ledger| {
        ledger.reached_sources.push(BLOB_PUT.to_string());
        ledger.reached_sources.sort();
    });
    assert_eq!(blockers(&unsupported), vec![PlaybackEdgeBlocker::UnsupportedSource(BLOB_PUT.to_string())]);
}

// r[verify molten.world_replay_boundary.completeness]
#[test]
fn a_missing_result_an_extra_value_and_a_duplicate_event_block_playback() {
    let mut missing = valid_request();
    with_ledger(&mut missing, |ledger| {
        ledger.observations.remove(0);
    });
    assert_eq!(blockers(&missing), vec![PlaybackEdgeBlocker::MissingObservation {
        step_position: first_step(&missing),
        logical_position: 0,
    }]);

    let mut extra = valid_request();
    let inventory = extra.boundary.inventory.clone();
    let stray = record(
        &inventory,
        slot(SlotSpec {
            step_position: second_step(&extra),
            logical_position: 2,
            source_id: DELIVERY,
            operation: "delivery-3",
        }),
        None,
    );
    with_ledger(&mut extra, |ledger| ledger.observations.push(stray));
    assert_eq!(blockers(&extra), vec![PlaybackEdgeBlocker::ExtraObservation {
        step_position: second_step(&extra),
        logical_position: 2,
    }]);

    let mut duplicate = valid_request();
    with_ledger(&mut duplicate, |ledger| {
        let repeated = ledger.observations[3].clone();
        ledger.observations.push(repeated);
    });
    assert!(blockers(&duplicate).contains(&PlaybackEdgeBlocker::DuplicateObservation {
        step_position: second_step(&duplicate),
        logical_position: 1,
    }));
}

// r[verify molten.world_replay_boundary.observations]
#[test]
fn a_result_bound_to_another_request_is_rejected() {
    let mut wrong = valid_request();
    with_ledger(&mut wrong, |ledger| {
        ledger.observations[0].slot.request_ref = digest("another-request");
        ledger.observations[0] = reidentify_observation(ledger.observations[0].clone());
    });
    assert_eq!(blockers(&wrong), vec![PlaybackEdgeBlocker::WrongRequest {
        step_position: first_step(&wrong),
        logical_position: 0,
    }]);
}

// r[verify molten.world_replay_boundary.ordering]
#[test]
fn reordered_events_report_the_earliest_divergence_and_arrival_never_orders() {
    let request = valid_request();
    let observations = &request.boundary.ledger.observations;
    assert!(
        observations[1].arrival_observation > observations[3].arrival_observation,
        "the fixture's arrivals run opposite to logical order"
    );
    let dispatched = playback_dispatch_order(observations)
        .into_iter()
        .map(|observation| observation.slot.operation_id.as_str())
        .collect::<Vec<_>>();
    assert_eq!(dispatched, ["read-1", "delivery-1", "send-1", "delivery-2"], "logical positions order dispatch");

    let mut reordered = valid_request();
    let second = second_step(&reordered);
    with_ledger(&mut reordered, |ledger| {
        let (send, delivery) = (ledger.observations[2].clone(), ledger.observations[3].clone());
        let mut moved_send = send.clone();
        moved_send.slot.logical_position = 1;
        let mut moved_delivery = delivery.clone();
        moved_delivery.slot.logical_position = 0;
        ledger.observations[2] = reidentify_observation(moved_delivery);
        ledger.observations[3] = reidentify_observation(moved_send);
    });
    assert_eq!(blockers(&reordered), vec![PlaybackEdgeBlocker::OrderingDivergence {
        step_position: second,
        logical_position: 0,
    }]);
}

// r[verify molten.world_replay_boundary.completeness]
#[test]
fn profile_adapter_protection_and_secrecy_drift_block_playback() {
    let mut profile = valid_request();
    with_inventory(&mut profile, |inventory| inventory.profile_ref = digest("another-profile"));
    assert_eq!(blockers(&profile), vec![PlaybackEdgeBlocker::ProfileDrift]);

    let mut adapter = valid_request();
    with_ledger(&mut adapter, |ledger| {
        ledger.observations[1].adapter_cohort_ref = digest("another-adapter");
        ledger.observations[1] = reidentify_observation(ledger.observations[1].clone());
    });
    let drifted = adapter.boundary.ledger.observations[1].observation_ref.clone();
    assert_eq!(blockers(&adapter), vec![PlaybackEdgeBlocker::AdapterDrift(drifted)]);

    let mut secret = valid_request();
    with_ledger(&mut secret, |ledger| {
        ledger.observations[0].protection = PlaybackMemberProtection::Public;
        ledger.observations[0] = reidentify_observation(ledger.observations[0].clone());
    });
    let exposed = secret.boundary.ledger.observations[0].observation_ref.clone();
    assert_eq!(blockers(&secret), vec![PlaybackEdgeBlocker::PlaintextSecret(exposed)]);
}

// r[verify molten.world_replay_boundary.observations]
#[test]
fn a_tampered_observation_or_ledger_is_rejected() {
    let mut observation = valid_request();
    with_ledger(&mut observation, |ledger| {
        ledger.observations[1].outcome = PlaybackSightingOutcome::Error {
            error_class: "timeout".to_string(),
        };
    });
    let tampered = observation.boundary.ledger.observations[1].observation_ref.clone();
    assert_eq!(blockers(&observation), vec![PlaybackEdgeBlocker::ObservationIdentityMismatch(tampered)]);

    let mut ledger = valid_request();
    ledger.boundary.ledger.slots[0].operation_id = "read-2".to_string();
    assert!(blockers(&ledger).contains(&PlaybackEdgeBlocker::LedgerIdentityMismatch));
}

// r[verify molten.world_replay_boundary.effect_sealing]
#[test]
fn an_external_mutation_cannot_be_declared_replayable() {
    let mut replayable = valid_request();
    with_inventory(&mut replayable, |inventory| {
        let send = inventory.sources.iter_mut().find(|source| source.source_id == SEND).expect("send source");
        send.handling = PlaybackSourceHandling::Deterministic;
    });
    let found = blockers(&replayable);
    assert!(found.contains(&PlaybackEdgeBlocker::MutationNotSealed(SEND.to_string())), "{found:?}");
}

// r[verify molten.world_replay_boundary.completeness]
#[test]
fn a_blocked_edge_or_an_unbound_ledger_blocks_the_playback_plan() {
    let mut missing = valid_request();
    with_ledger(&mut missing, |ledger| {
        ledger.observations.remove(0);
    });
    let issues = plan_playback(&missing).expect_err("blocked boundary");
    assert!(issues.contains(&PlaybackIssue::ObservationBoundary(PlaybackEdgeBlocker::MissingObservation {
        step_position: first_step(&missing),
        logical_position: 0,
    })));

    let mut unbound = valid_request();
    with_ledger(&mut unbound, |ledger| ledger.reached_sources.retain(|source| source != CLOCK));
    admit(&unbound).expect("the changed ledger is itself admissible");
    let issues = plan_playback(&unbound).expect_err("the capsule does not carry the new ledger");
    assert!(
        issues.iter().any(
            |issue| matches!(issue, PlaybackIssue::MissingClosureRole { role, .. } if role == "observation-ledger")
        ),
        "{issues:?}"
    );
}
