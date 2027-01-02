use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

fn four_zone_admitted() -> AdmittedMembershipView {
    let profile = profile(MembershipProviderKind::Static);
    let descriptors = vec![
        descriptor(DescriptorSpec {
            node_id: "node-a",
            zone: "zone-a",
            descriptor_label: "descriptor-node-a",
        }),
        descriptor(DescriptorSpec {
            node_id: "node-b",
            zone: "zone-b",
            descriptor_label: "descriptor-node-b",
        }),
        descriptor(DescriptorSpec {
            node_id: "node-c",
            zone: "zone-c",
            descriptor_label: "descriptor-node-c",
        }),
        descriptor(DescriptorSpec {
            node_id: "node-d",
            zone: "zone-d",
            descriptor_label: "descriptor-node-d",
        }),
    ];
    let view = view(&profile, &descriptors);
    debug_assert_eq!(descriptors.len(), 4);
    debug_assert_eq!(view.members.len(), 4);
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
    request.failure_observations = vec![observation(ObservationSpec {
        node_id: "node-a",
        class: FailureObservationClass::Unavailable,
        event_label: "unavailable-node-a",
    })];
    debug_assert!(request.requirements.allow_degraded);
    debug_assert_eq!(request.requirements.replica_count, replicas);
    request
}

pub(super) fn planned(outcome: Result<PlacementOutcome, Vec<MembershipIssue>>) -> PlacementPlan {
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
        descriptor.labels.insert(
            0,
            label(LabelSpec {
                key: "rack",
                value: value,
                authority: LabelAuthority::Authoritative,
                evidence_label: &evidence,
            }),
        );
        descriptor
    };
    let descriptors = vec![
        rack(
            descriptor(DescriptorSpec {
                node_id: "node-a",
                zone: "zone-a",
                descriptor_label: "descriptor-node-a",
            }),
            "rack-1",
        ),
        rack(
            descriptor(DescriptorSpec {
                node_id: "node-b",
                zone: "zone-b",
                descriptor_label: "descriptor-node-b",
            }),
            "rack-1",
        ),
        rack(
            descriptor(DescriptorSpec {
                node_id: "node-c",
                zone: "zone-a",
                descriptor_label: "descriptor-node-c",
            }),
            "rack-2",
        ),
        rack(
            descriptor(DescriptorSpec {
                node_id: "node-d",
                zone: "zone-d",
                descriptor_label: "descriptor-node-d",
            }),
            "rack-3",
        ),
    ];
    let view = view(&profile, &descriptors);
    let admitted = validate_membership_view(&profile, &view, &descriptors, NOW, &test_ref("compatibility-v1"))
        .expect("admitted membership view");
    let mut request = placement_request_with(&admitted, 2);
    request.requirements.allow_degraded = true;
    request.requirements.anti_affinity_label_keys = vec!["rack".to_string(), "zone".to_string()];
    request.failure_observations = vec![observation(ObservationSpec {
        node_id: "node-d",
        class: FailureObservationClass::Suspected,
        event_label: "suspected-node-d",
    })];
    // node-a ranks first among healthy nodes; {node-a, node-d} would be found before {node-b, node-c}.
    let plan = planned(plan_placement(&admitted, &request));
    assert!(!plan.degraded, "{plan:?}");
    let nodes = plan.roles.iter().map(|role| role.node_id.as_str()).collect::<Vec<_>>();
    assert!(!nodes.contains(&"node-d"), "{nodes:?}");
    assert_eq!(planned(plan_placement_by_orderings(&admitted, &request)), plan);
}

pub(super) struct DetectorSpec<'a> {
    pub(super) profile_label: &'a str,
    pub(super) basis_label: &'a str,
}

pub(super) fn detector(spec: DetectorSpec<'_>) -> FailureDetectorProfile {
    FailureDetectorProfile {
        profile_id: format!("detector-{}", spec.profile_label),
        profile_ref: test_ref(spec.profile_label),
        time_basis_ref: test_ref(spec.basis_label),
        ..detector_profile()
    }
}

pub(super) struct TimedObsSpec<'a> {
    pub(super) node_id: &'a str,
    pub(super) class: FailureObservationClass,
    pub(super) detector_label: &'a str,
    pub(super) observed_at_ticks: u64,
}

pub(super) fn timed_observation(spec: TimedObsSpec<'_>) -> FailureObservation {
    let event_label = format!("{}-{}-{}", spec.detector_label, spec.node_id, spec.observed_at_ticks);
    FailureObservation {
        detector_profile_ref: test_ref(spec.detector_label),
        observed_at_ticks: spec.observed_at_ticks,
        ..observation(ObservationSpec {
            node_id: spec.node_id,
            class: spec.class,
            event_label: &event_label,
        })
    }
}

// r[verify molten.fabric_membership.healthy_first_placement_and_time_basis_reduction]
#[test]
fn failure_reduction_is_independent_of_input_order() {
    let admitted = admitted();
    let profiles = vec![
        detector(DetectorSpec {
            profile_label: "detector-one",
            basis_label: "basis-shared",
        }),
        detector(DetectorSpec {
            profile_label: "detector-two",
            basis_label: "basis-shared",
        }),
    ];
    let observations = vec![
        timed_observation(TimedObsSpec {
            node_id: "node-a",
            class: FailureObservationClass::Suspected,
            detector_label: "detector-one",
            observed_at_ticks: OBSERVED_AT,
        }),
        timed_observation(TimedObsSpec {
            node_id: "node-a",
            class: FailureObservationClass::Suspected,
            detector_label: "detector-two",
            observed_at_ticks: OBSERVED_AT,
        }),
        timed_observation(TimedObsSpec {
            node_id: "node-b",
            class: FailureObservationClass::Unavailable,
            detector_label: "detector-one",
            observed_at_ticks: OBSERVED_AT - 5,
        }),
        timed_observation(TimedObsSpec {
            node_id: "node-b",
            class: FailureObservationClass::Reachable,
            detector_label: "detector-two",
            observed_at_ticks: OBSERVED_AT,
        }),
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
