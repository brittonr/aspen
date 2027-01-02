use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

// r[verify molten.fabric_membership.membership_views]
// r[verify molten.fabric_membership.locality]
#[test]
fn source_scoped_view_admits_sorted_compatible_descriptors_and_rejects_stale_or_advisory_inputs() {
    let profile = profile(MembershipProviderKind::Static);
    let descriptors = descriptors();
    let view = view(&profile, &descriptors);
    let admitted = validate_membership_view(&profile, &view, &descriptors, NOW, &test_ref("compatibility-v1"))
        .expect("valid view");
    assert_eq!(admitted.view.epoch, VIEW_EPOCH);
    assert_eq!(admitted.descriptors.len(), descriptors.len());

    let stale_now = VALID_UNTIL + 1;
    let stale = validate_membership_view(&profile, &view, &descriptors, stale_now, &test_ref("compatibility-v1"))
        .expect_err("stale view denied");
    assert!(stale.contains(&MembershipIssue::StaleView));

    let mut duplicate = view.clone();
    duplicate.members.swap(0, 1);
    let unordered = validate_membership_view(&profile, &duplicate, &descriptors, NOW, &test_ref("compatibility-v1"))
        .expect_err("unordered members denied");
    assert!(unordered.contains(&MembershipIssue::MembersNotStrictlyOrdered));

    let mut incompatible = descriptors.clone();
    incompatible[0].compatibility_ref = test_ref("incompatible-profile");
    let mismatch = validate_membership_view(&profile, &view, &incompatible, NOW, &test_ref("compatibility-v1"))
        .expect_err("incompatible descriptor denied");
    assert!(mismatch.contains(&MembershipIssue::CompatibilityMismatch("node-a".to_string())));
}

// r[verify molten.fabric_membership.failure_detector]
#[test]
fn failure_observations_reduce_deterministically_without_mutating_membership() {
    let admitted = admitted();
    let profiles = vec![detector_profile()];
    let observations = vec![
        observation(ObservationSpec {
            node_id: "node-a",
            class: FailureObservationClass::Reachable,
            event_label: "reachable-node-a",
        }),
        observation(ObservationSpec {
            node_id: "node-a",
            class: FailureObservationClass::Suspected,
            event_label: "suspected-node-a",
        }),
    ];
    let reduced = reduce_failure_observations(&admitted, &profiles, &observations, NOW).expect("observations reduce");
    assert_eq!(reduced["node-a"].class, FailureObservationClass::Suspected);
    assert_eq!(admitted.view.members.len(), descriptors().len());

    let unknown = vec![observation(ObservationSpec {
        node_id: "node-z",
        class: FailureObservationClass::Unavailable,
        event_label: "unavailable-node-z",
    })];
    let issues = reduce_failure_observations(&admitted, &profiles, &unknown, NOW).expect_err("unknown subject denied");
    assert!(issues.contains(&MembershipIssue::UnknownObservationSubject("node-z".to_string())));
}

// r[verify molten.fabric_membership.placement]
// r[verify molten.fabric_membership.authority_separation]
#[test]
fn placement_is_deterministic_capacity_bounded_and_advisory() {
    let admitted = admitted();
    let request = placement_request();
    let first = plan_placement(&admitted, &request).expect("plan");
    let second = plan_placement(&admitted, &request).expect("repeat plan");
    assert_eq!(first, second);
    let PlacementOutcome::Planned(plan) = first else {
        panic!("expected planned placement")
    };
    assert!(plan.advisory_only);
    assert!(!plan.degraded);
    assert_eq!(plan.roles.len(), usize::try_from(REPLICA_COUNT).expect("small replica count"));
    assert_eq!(plan.roles[0].node_id, "node-b");
    assert_ne!(
        admitted.descriptors[&plan.roles[0].node_id].label("zone").expect("zone").value,
        admitted.descriptors[&plan.roles[1].node_id].label("zone").expect("zone").value
    );
    assert_eq!(plan.residual_capacity["node-b"].cpu_millis, CPU_CAPACITY - CPU_REQUEST);

    let mut with_current_assignment = placement_request();
    with_current_assignment.requirements.replica_count = 1;
    with_current_assignment.current_assignments = vec![CurrentRoleAssignment {
        assignment_ref: test_ref("current-assignment-node-b"),
        node_id: "node-b".to_string(),
        service_id: "service-a".to_string(),
        role_kind: "replica".to_string(),
        assignment_epoch: ASSIGNMENT_EPOCH,
        active: true,
    }];
    let PlacementOutcome::Planned(with_current_plan) =
        plan_placement(&admitted, &with_current_assignment).expect("plan around current assignment")
    else {
        panic!("current assignment should leave one distinct zone")
    };
    assert_eq!(with_current_plan.roles[0].node_id, "node-a");
}

// r[verify molten.fabric_membership.placement]
#[test]
fn split_views_weak_labels_suspicion_and_capacity_fail_closed() {
    let admitted = admitted();
    let mut split = placement_request();
    split.conflicting_view_refs = vec![test_ref("conflicting-view")];
    let PlacementOutcome::Unsatisfied(split_outcome) = plan_placement(&admitted, &split).expect("split outcome") else {
        panic!("split views must not plan")
    };
    assert_eq!(split_outcome.constraints[0].kind, UnsatisfiedConstraintKind::ConflictingViews);

    let mut suspected = placement_request();
    suspected.failure_observations = vec![
        observation(ObservationSpec {
            node_id: "node-a",
            class: FailureObservationClass::Suspected,
            event_label: "suspected-node-a",
        }),
        observation(ObservationSpec {
            node_id: "node-b",
            class: FailureObservationClass::Unavailable,
            event_label: "unavailable-node-b",
        }),
    ];
    let PlacementOutcome::Unsatisfied(suspected_outcome) =
        plan_placement(&admitted, &suspected).expect("suspected outcome")
    else {
        panic!("failure policy must deny insufficient candidates")
    };
    assert!(
        suspected_outcome
            .constraints
            .iter()
            .any(|constraint| constraint.kind == UnsatisfiedConstraintKind::FailurePolicy)
    );

    let mut advisory = admitted.clone();
    advisory.descriptors.get_mut("node-a").expect("node-a").labels[0].authority = LabelAuthority::Advisory;
    advisory.descriptors.get_mut("node-b").expect("node-b").labels[0].authority = LabelAuthority::Advisory;
    advisory.descriptors.get_mut("node-c").expect("node-c").labels[0].authority = LabelAuthority::Advisory;
    let PlacementOutcome::Unsatisfied(label_outcome) =
        plan_placement(&advisory, &placement_request()).expect("label outcome")
    else {
        panic!("advisory labels must not satisfy hard authority")
    };
    assert!(
        label_outcome
            .constraints
            .iter()
            .any(|constraint| constraint.kind == UnsatisfiedConstraintKind::RequiredLabel)
    );

    let mut exhausted = placement_request();
    exhausted.current_reservations = admitted
        .view
        .members
        .iter()
        .map(|member| CapacityReservation {
            reservation_ref: test_ref(&format!("reservation-{}", member.node_id)),
            node_id: member.node_id.clone(),
            resources: admitted.descriptors[&member.node_id].capacity,
            assignment_epoch: ASSIGNMENT_EPOCH,
            released: false,
        })
        .collect();
    let PlacementOutcome::Unsatisfied(capacity_outcome) =
        plan_placement(&admitted, &exhausted).expect("capacity outcome")
    else {
        panic!("exhausted capacity must not plan")
    };
    assert!(
        capacity_outcome
            .constraints
            .iter()
            .any(|constraint| constraint.kind == UnsatisfiedConstraintKind::InsufficientCapacity)
    );
}

/// Pins the order in which placement-request validation reports issues, including the checks it
/// repeats for every current assignment.
// r[verify molten.fabric_membership.placement]
#[test]
fn placement_request_validation_reports_issues_in_a_fixed_order() {
    let admitted = admitted();
    let mut request = placement_request();
    request.requirements.replica_count = 0;
    let unknown = CurrentRoleAssignment {
        assignment_ref: test_ref("duplicated-assignment"),
        node_id: "node-z".to_string(),
        service_id: "service-a".to_string(),
        role_kind: "replica".to_string(),
        assignment_epoch: 0,
        active: true,
    };
    request.current_assignments = vec![unknown.clone(), unknown];
    request.tie_break_order = Vec::new();
    assert_eq!(
        plan_placement(&admitted, &request),
        Err(vec![
            MembershipIssue::ReplicaLimitExceeded,
            MembershipIssue::ZeroEpoch,
            MembershipIssue::CurrentAssignmentUnknownNode("node-z".to_string()),
            MembershipIssue::DuplicateValue("current-assignment-ref"),
            MembershipIssue::ZeroEpoch,
            MembershipIssue::CurrentAssignmentUnknownNode("node-z".to_string()),
            MembershipIssue::DuplicateValue("tie-break-order-or-membership-mismatch"),
        ])
    );
}
