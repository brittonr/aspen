use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

fn four_zone_admitted() -> AdmittedMembershipView {
    let profile = profile(MembershipProviderKind::Static);
    let descriptors = vec![
        descriptor("node-a", "zone-a", "descriptor-node-a"),
        descriptor("node-b", "zone-b", "descriptor-node-b"),
        descriptor("node-c", "zone-c", "descriptor-node-c"),
        descriptor("node-d", "zone-d", "descriptor-node-d"),
    ];
    let view = view(&profile, &descriptors);
    validate_membership_view(&profile, &view, &descriptors, NOW, &test_ref("compatibility-v1"))
        .expect("admitted membership view")
}

const HEALTHY_PREFERENCE: u32 = 10;
const DEGRADED_EXTRA_PREFERENCE: u32 = 90;

/// node-a scores 100 but is `Unavailable`; every other node is healthy and scores 10.
fn degraded_preference_request(admitted: &AdmittedMembershipView, replicas: u32) -> PlacementRequest {
    let mut request = placement_request_with(admitted, replicas);
    request.requirements.allow_degraded = true;
    request.requirements.preferred_labels = vec![
        PreferredLabel {
            key: "region".to_string(),
            value: "east".to_string(),
            minimum_authority: LabelAuthority::OperatorDeclared,
            weight: HEALTHY_PREFERENCE,
        },
        PreferredLabel {
            key: "zone".to_string(),
            value: "zone-a".to_string(),
            minimum_authority: LabelAuthority::Authoritative,
            weight: DEGRADED_EXTRA_PREFERENCE,
        },
    ];
    request.failure_observations = vec![observation(
        "node-a",
        FailureObservationClass::Unavailable,
        "unavailable-node-a",
    )];
    request
}

fn planned(outcome: Result<PlacementOutcome, Vec<MembershipIssue>>) -> PlacementPlan {
    match outcome.expect("placement outcome") {
        PlacementOutcome::Planned(plan) => plan,
        PlacementOutcome::Unsatisfied(unsatisfied) => panic!("expected a plan, got {unsatisfied:?}"),
    }
}

// r[verify molten.fabric_membership.healthy_first_placement_and_time_basis_reduction]
#[test]
fn higher_preference_unavailable_node_does_not_displace_healthy_nodes() {
    let admitted = four_zone_admitted();
    for replicas in [1_u32, 2, 3] {
        let request = degraded_preference_request(&admitted, replicas);
        for outcome in [
            plan_placement(&admitted, &request),
            plan_placement_by_orderings(&admitted, &request),
        ] {
            let plan = planned(outcome);
            assert!(!plan.degraded, "replicas={replicas}: healthy nodes suffice");
            assert!(plan.roles.iter().all(|role| role.node_id != "node-a"), "replicas={replicas}: {plan:?}");
            assert!(plan.roles.iter().all(|role| role.preference_score == u64::from(HEALTHY_PREFERENCE)));
        }
    }
}

// r[verify molten.fabric_membership.healthy_first_placement_and_time_basis_reduction]
#[test]
fn degraded_nodes_are_used_only_when_healthy_nodes_are_insufficient() {
    let admitted = four_zone_admitted();
    let request = degraded_preference_request(&admitted, 4);
    let plan = planned(plan_placement(&admitted, &request));
    assert!(plan.degraded, "a fourth replica needs the unavailable node");
    let degraded_roles = plan.roles.iter().filter(|role| role.node_id == "node-a").count();
    assert_eq!(degraded_roles, 1);
    assert_eq!(plan_placement_by_orderings(&admitted, &request).map(|outcome| planned(Ok(outcome))), Ok(plan));

    let mut denied = request;
    denied.requirements.allow_degraded = false;
    let PlacementOutcome::Unsatisfied(unsatisfied) = plan_placement(&admitted, &denied).expect("outcome") else {
        panic!("degraded fallback requires allow_degraded")
    };
    assert!(
        unsatisfied
            .constraints
            .iter()
            .any(|constraint| constraint.kind == UnsatisfiedConstraintKind::FailurePolicy)
    );
}

/// The first plan found uses the fewest degraded replicas even when a lexicographically earlier
/// candidate set would mix a healthy node with a degraded one.
// r[verify molten.fabric_membership.healthy_first_placement_and_time_basis_reduction]
#[test]
fn degraded_fallback_minimizes_degraded_replicas() {
    let profile = profile(MembershipProviderKind::Static);
    // node-a conflicts with node-b on `rack` and with node-c on `zone`; node-b and node-c are
    // compatible; node-d is degraded and compatible with node-a.
    let rack = |mut descriptor: NodeDescriptor, value: &str| {
        let evidence = format!("rack-{}", descriptor.node_id);
        descriptor.labels.insert(0, label("rack", value, LabelAuthority::Authoritative, &evidence));
        descriptor
    };
    let descriptors = vec![
        rack(descriptor("node-a", "zone-a", "descriptor-node-a"), "rack-1"),
        rack(descriptor("node-b", "zone-b", "descriptor-node-b"), "rack-1"),
        rack(descriptor("node-c", "zone-a", "descriptor-node-c"), "rack-2"),
        rack(descriptor("node-d", "zone-d", "descriptor-node-d"), "rack-3"),
    ];
    let view = view(&profile, &descriptors);
    let admitted = validate_membership_view(&profile, &view, &descriptors, NOW, &test_ref("compatibility-v1"))
        .expect("admitted membership view");
    let mut request = placement_request_with(&admitted, 2);
    request.requirements.allow_degraded = true;
    request.requirements.anti_affinity_label_keys = vec!["rack".to_string(), "zone".to_string()];
    request.failure_observations = vec![observation(
        "node-d",
        FailureObservationClass::Suspected,
        "suspected-node-d",
    )];
    // node-a ranks first among healthy nodes; {node-a, node-d} would be found before {node-b, node-c}.
    let plan = planned(plan_placement(&admitted, &request));
    assert!(!plan.degraded, "{plan:?}");
    let nodes = plan.roles.iter().map(|role| role.node_id.as_str()).collect::<Vec<_>>();
    assert!(!nodes.contains(&"node-d"), "{nodes:?}");
    assert_eq!(planned(plan_placement_by_orderings(&admitted, &request)), plan);
}

fn detector(profile_label: &str, basis_label: &str) -> FailureDetectorProfile {
    FailureDetectorProfile {
        profile_id: format!("detector-{profile_label}"),
        profile_ref: test_ref(profile_label),
        time_basis_ref: test_ref(basis_label),
        ..detector_profile()
    }
}

fn timed_observation(
    node_id: &str,
    class: FailureObservationClass,
    detector_label: &str,
    observed_at_ticks: u64,
) -> FailureObservation {
    FailureObservation {
        detector_profile_ref: test_ref(detector_label),
        observed_at_ticks,
        ..observation(node_id, class, &format!("{detector_label}-{node_id}-{observed_at_ticks}"))
    }
}

// r[verify molten.fabric_membership.healthy_first_placement_and_time_basis_reduction]
#[test]
fn failure_reduction_is_independent_of_input_order() {
    let admitted = admitted();
    let profiles = vec![
        detector("detector-one", "basis-shared"),
        detector("detector-two", "basis-shared"),
    ];
    let observations = vec![
        timed_observation("node-a", FailureObservationClass::Suspected, "detector-one", OBSERVED_AT),
        timed_observation("node-a", FailureObservationClass::Suspected, "detector-two", OBSERVED_AT),
        timed_observation("node-b", FailureObservationClass::Unavailable, "detector-one", OBSERVED_AT - 5),
        timed_observation("node-b", FailureObservationClass::Reachable, "detector-two", OBSERVED_AT),
    ];
    let forward = reduce_failure_observations(&admitted, &profiles, &observations, NOW).expect("forward");
    let mut reversed_input = observations.clone();
    reversed_input.reverse();
    let reversed = reduce_failure_observations(&admitted, &profiles, &reversed_input, NOW).expect("reversed");
    assert_eq!(forward, reversed);
    let expected_tie_winner = test_ref("detector-one").max(test_ref("detector-two"));
    assert_eq!(forward["node-a"].detector_profile_ref, expected_tie_winner);
    assert_eq!(forward["node-b"].class, FailureObservationClass::Reachable, "same basis: latest wins");
    assert_eq!(forward["node-b"].observed_at_ticks, OBSERVED_AT);
}

// r[verify molten.fabric_membership.healthy_first_placement_and_time_basis_reduction]
#[test]
fn failure_reduction_never_compares_ticks_across_time_bases() {
    let admitted = admitted();
    let profiles = vec![
        detector("detector-basis-a", "basis-a"),
        detector("detector-basis-b", "basis-b"),
    ];
    // Raw ticks would say node-a recovered (95 > 80), but the ticks belong to unrelated bases.
    let observations = vec![
        timed_observation("node-a", FailureObservationClass::Unavailable, "detector-basis-a", OBSERVED_AT - 10),
        timed_observation("node-a", FailureObservationClass::Reachable, "detector-basis-b", OBSERVED_AT + 5),
    ];
    for input in [
        observations.clone(),
        observations.iter().rev().cloned().collect::<Vec<_>>(),
    ] {
        let reduced = reduce_failure_observations(&admitted, &profiles, &input, NOW).expect("reduction");
        assert_eq!(reduced["node-a"].class, FailureObservationClass::Unavailable);
        assert_eq!(reduced["node-a"].detector_profile_ref, test_ref("detector-basis-a"));
    }

    // Within one shared basis the later Reachable observation does supersede the earlier one.
    let shared = vec![
        detector("detector-basis-a", "basis-a"),
        detector("detector-basis-b", "basis-a"),
    ];
    let reduced = reduce_failure_observations(&admitted, &shared, &observations, NOW).expect("shared basis");
    assert_eq!(reduced["node-a"].class, FailureObservationClass::Reachable);
}

/// Four anti-affine replicas over 27 healthy nodes in each of three zones plus one degraded node
/// in a fourth zone: the zero-degraded pass is infeasible and must not consume the step bound
/// before the degraded fallback runs.
// r[verify molten.fabric_membership.healthy_first_placement_and_time_basis_reduction]
#[test]
fn degraded_fallback_stays_reachable_when_healthy_zones_are_insufficient() {
    const HEALTHY_PER_ZONE: usize = 27;
    const HEALTHY_ZONES: usize = 3;
    let profile = profile(MembershipProviderKind::Static);
    let mut descriptors = (0..HEALTHY_PER_ZONE * HEALTHY_ZONES)
        .map(|i| {
            descriptor(&format!("node-{i:04}"), &format!("zone-{}", i % HEALTHY_ZONES), &format!("descriptor-{i}"))
        })
        .collect::<Vec<_>>();
    let degraded_index = descriptors.len();
    let degraded_node = format!("node-{degraded_index:04}");
    descriptors.push(descriptor(&degraded_node, "zone-3", &format!("descriptor-{degraded_index}")));
    let view = view(&profile, &descriptors);
    let admitted = validate_membership_view(&profile, &view, &descriptors, NOW, &test_ref("compatibility-v1"))
        .expect("admitted membership view");
    let mut request = placement_request_with(&admitted, 4);
    request.requirements.allow_degraded = true;
    request.failure_observations = vec![observation(
        &degraded_node,
        FailureObservationClass::Unavailable,
        "unavailable-fourth-zone",
    )];

    let plan = planned(plan_placement(&admitted, &request));
    assert!(plan.degraded);
    assert_eq!(plan.roles.len(), 4);
    assert_eq!(plan.roles.iter().filter(|role| role.node_id == degraded_node).count(), 1);
    let zones = plan
        .roles
        .iter()
        .map(|role| admitted.descriptors[&role.node_id].label("zone").expect("zone").value.clone())
        .collect::<alloc::collections::BTreeSet<_>>();
    assert_eq!(zones.len(), 4, "every replica lands in a distinct zone");

    // Without the degraded fallback the request is unsatisfied, not a search-limit failure.
    request.requirements.allow_degraded = false;
    let PlacementOutcome::Unsatisfied(unsatisfied) = plan_placement(&admitted, &request).expect("bounded outcome")
    else {
        panic!("three healthy zones cannot host four anti-affine replicas")
    };
    assert!(
        unsatisfied
            .constraints
            .iter()
            .any(|constraint| constraint.kind == UnsatisfiedConstraintKind::AntiAffinity)
    );
}
