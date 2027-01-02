use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

// r[verify molten.compute_capacity.offers]
#[test]
fn compute_capacity_two_hosts_offer_eligibility_and_reasons() {
    let state = two_hosts();
    let request = input(TestRequest {
        host: "host-a",
        operation: "a",
        memory: "device-memory",
        amount: 90,
    });
    assert_eq!(eligibility(&state, &request), Eligibility::Eligible);
    let mut mismatch = request.clone();
    mismatch.compatibility.runtime = Some("unified".into());
    assert_eq!(eligibility(&state, &mismatch), Eligibility::Rejected(CapacityIssue::Incompatible));
    let mut stale = request.clone();
    stale.now = 100;
    assert_eq!(eligibility(&state, &stale), Eligibility::Rejected(CapacityIssue::Stale));
    let mut unsupported = request.clone();
    unsupported.granularity = Granularity::Mesh;
    assert_eq!(eligibility(&state, &unsupported), Eligibility::Rejected(CapacityIssue::Unsupported));
    let mut unavailable = state.clone();
    unavailable.offers.get_mut("host-a").unwrap().health = Health::Unavailable;
    assert_eq!(eligibility(&unavailable, &request), Eligibility::Rejected(CapacityIssue::Unavailable));
    let mut too_large = request;
    too_large.claims[0].quantity = 101;
    assert_eq!(eligibility(&state, &too_large), Eligibility::Rejected(CapacityIssue::InsufficientCapacity));
    assert_eq!(
        eligibility(
            &state,
            &input(TestRequest {
                host: "host-b",
                operation: "b",
                memory: "shared-memory",
                amount: 90
            })
        ),
        Eligibility::Eligible
    );
}

// r[verify molten.compute_capacity.backing_pools]
// r[verify molten.compute_capacity.reservation_authority]
#[test]
fn compute_capacity_atomic_shared_pool_alias_partition_and_idempotency() {
    let mut state = two_hosts();
    let offer = state.offers.get_mut("host-b").unwrap();
    offer.pools.retain(|p| p.id == "shared-memory");
    offer.views = ["cpu", "accelerator", "alias", "partition"]
        .into_iter()
        .map(|id| View {
            id: id.into(),
            device_id: "same-device".into(),
            partition_id: Some(id.into()),
            granularity: if id == "partition" {
                Granularity::Partition
            } else {
                Granularity::Alias
            },
            backing_pools: vec!["shared-memory".into()],
            is_grouping_enforced: true,
        })
        .collect();
    let mut first = input(TestRequest {
        host: "host-b",
        operation: "first",
        memory: "shared-memory",
        amount: 60,
    });
    first.claims.pop();
    first.view_id = "cpu".into();
    first.granularity = Granularity::Alias;
    state = reserved(&state, &first);
    let duplicate = reserve(&state, &first);
    assert!(matches!(duplicate.decision, ReservationOutcome::Existing { .. }));
    assert_eq!(duplicate.state, state);
    let mut second = input(TestRequest {
        host: "host-b",
        operation: "second",
        memory: "shared-memory",
        amount: 60,
    });
    second.claims.pop();
    second.view_id = "accelerator".into();
    second.granularity = Granularity::Alias;
    assert_eq!(eligibility(&state, &second), Eligibility::Rejected(CapacityIssue::InsufficientCapacity));
    for view in ["alias", "partition"] {
        second.view_id = view.into();
        second.granularity = if view == "partition" {
            Granularity::Partition
        } else {
            Granularity::Alias
        };
        assert_eq!(eligibility(&state, &second), Eligibility::Rejected(CapacityIssue::InsufficientCapacity));
    }
    assert_eq!(state.allocations.len(), 1);
    let mut conflicting = first.clone();
    conflicting.consumer_id = "other".into();
    assert!(matches!(
        reserve(&state, &conflicting).decision,
        ReservationOutcome::Rejected(CapacityIssue::WrongOwner)
    ));
}

// r[verify molten.compute_capacity.backing_pools]
#[test]
fn compute_capacity_observed_free_basis_and_missing_observations() {
    let mut state = two_hosts();
    let offer = state.offers.get_mut("host-b").unwrap();
    offer.pools.retain(|p| p.id == "shared-memory");
    offer.views[0].backing_pools = vec!["shared-memory".into()];
    let mut first = input(TestRequest {
        host: "host-b",
        operation: "first",
        memory: "shared-memory",
        amount: 40,
    });
    first.claims.pop();
    state = reserved(&state, &first);
    let mut next_offer = state.offers["host-b"].clone();
    next_offer.revision = 2;
    next_offer.observed_at = 21;
    next_offer.pools[0].observed_free = Some(60);
    next_offer.pools[0].is_observation_debited = true;
    next_offer.observation_charge_cursor = Some(state.charge_cursor);
    state = observe(&state, next_offer).unwrap();
    let mut second = input(TestRequest {
        host: "host-b",
        operation: "second",
        memory: "shared-memory",
        amount: 60,
    });
    second.claims.pop();
    second.offer_revision = 2;
    second.now = 22;
    assert_eq!(eligibility(&state, &second), Eligibility::Eligible);
    state = reserved(&state, &second);
    let mut third = input(TestRequest {
        host: "host-b",
        operation: "third",
        memory: "shared-memory",
        amount: 1,
    });
    third.claims.pop();
    third.offer_revision = 2;
    third.now = 22;
    assert_eq!(eligibility(&state, &third), Eligibility::Rejected(CapacityIssue::InsufficientCapacity));
    let mut missing = state.offers["host-b"].clone();
    missing.revision = 3;
    missing.observed_at = 23;
    missing.pools[0].observed_free = None;
    missing.pools[0].observed_used = None;
    state = observe(&state, missing).unwrap();
    third.offer_revision = 3;
    third.now = 24;
    assert_eq!(eligibility(&state, &third), Eligibility::Rejected(CapacityIssue::InsufficientEvidence));
}

// r[verify molten.compute_capacity.reservation_authority]
#[test]
fn compute_capacity_cross_host_serving_is_charged_once() {
    let mut host_a = offer("host-a", false);
    host_a.pools.push(pool("host-memory", PoolKind::UnifiedMemoryBytes, 100, Some(100), false));
    host_a.views.push(View {
        id: "cpu-execution".into(),
        device_id: "host-a-cpu".into(),
        partition_id: None,
        granularity: Granularity::Alias,
        backing_pools: vec!["host-memory".into()],
        is_grouping_enforced: true,
    });
    let state = observe(&CapacityState::default(), host_a).unwrap();
    let mut state = observe(&state, offer("host-b", true)).unwrap();
    let mut serving = input(TestRequest {
        host: "host-b",
        operation: "serving",
        memory: "shared-memory",
        amount: 80,
    });
    serving.kind = AllocationKind::ServingDeployment;
    state = reserved(&state, &serving);
    // Independent agent executions on host A reference deployment B.
    for operation in ["worker1", "worker2"] {
        let mut worker = input(TestRequest {
            host: "host-a",
            operation: operation,
            memory: "host-memory",
            amount: 40,
        });
        worker.serving_allocation_id = Some("serving".into());
        worker.view_id = "cpu-execution".into();
        worker.granularity = Granularity::Alias;
        worker.claims.pop();
        state = reserved(&state, &worker);
    }
    assert_eq!(
        charged(&state, admission::PoolKey {
            host_id: "host-b",
            pool_id: "shared-memory"
        }),
        Some(80)
    );
    assert_eq!(state.allocations.len(), 3);
    assert_eq!(
        release(&state, &ReleaseInput {
            owner: owner("serving"),
            backend_evidence: Some(evidence("serving"))
        })
        .issue,
        Some(CapacityIssue::UncertainRelease)
    );
}

// r[verify molten.compute_capacity.reservation_authority]
#[test]
fn compute_capacity_rechecks_authority_before_effects() {
    let state = two_hosts();
    let request = input(TestRequest {
        host: "host-a",
        operation: "op",
        memory: "device-memory",
        amount: 10,
    });
    let mut cases = Vec::new();
    let mut stale_host = request.clone();
    stale_host.host_incarnation = "previous".into();
    cases.push((stale_host, CapacityIssue::Stale));
    let mut stale_device = request.clone();
    stale_device.device_incarnation = "previous".into();
    cases.push((stale_device, CapacityIssue::Stale));
    let mut stale_revision = request.clone();
    stale_revision.offer_revision = 0;
    cases.push((stale_revision, CapacityIssue::Stale));
    let mut expired = request.clone();
    expired.now = 100;
    cases.push((expired, CapacityIssue::Stale));
    let mut incompatible = request.clone();
    incompatible.compatibility.backend = Some("other".into());
    cases.push((incompatible, CapacityIssue::Incompatible));
    let mut revoked = request.clone();
    revoked.grant.is_revoked = true;
    cases.push((revoked, CapacityIssue::RevokedGrant));
    let mut invalid = request.clone();
    invalid.grant.is_valid = false;
    cases.push((invalid, CapacityIssue::InvalidGrant));
    for (input, issue) in cases {
        let result = reserve(&state, &input);
        assert_eq!(result.decision, ReservationOutcome::Rejected(issue));
        assert_eq!(result.state, state);
    }
    let mut weak = state.clone();
    weak.offers.get_mut("host-a").unwrap().label_authority = crate::fabric_membership::LabelAuthority::Advisory;
    assert_eq!(reserve(&weak, &request).decision, ReservationOutcome::Rejected(CapacityIssue::WeakAuthority));
    let mut unknown = state.clone();
    unknown.offers.get_mut("host-a").unwrap().compatibility.runtime = None;
    assert_eq!(
        reserve(&unknown, &request).decision,
        ReservationOutcome::Rejected(CapacityIssue::InsufficientEvidence)
    );
    assert!(matches!(reserve(&state, &request).decision, ReservationOutcome::Reserved { effects, .. }
        if effects == vec![EffectIntent::PersistReservation("op".into()), EffectIntent::Activate("op".into())]));
}
