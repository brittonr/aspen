//! Positive and planted negative verification tests for advisory-vs-committed
//! epoch separation, generic deterministic actor owner selection, and incarnation fencing.
//!
//! r[verify molten.fabric_membership.live_liveness_and_epoch_placement]

use super::*;

struct EpochSpec<'a> {
    membership_epoch: u64,
    placement_epoch: u64,
    fencing_token: u64,
    active_nodes: &'a [&'a str],
    unavailable_nodes: &'a [&'a str],
}

fn committed_epoch(spec: EpochSpec<'_>) -> CommittedEpochToken {
    CommittedEpochToken {
        schema: COMMITTED_EPOCH_TOKEN_SCHEMA.to_string(),
        membership_epoch: spec.membership_epoch,
        placement_epoch: spec.placement_epoch,
        raft_term: 3,
        raft_log_index: spec.placement_epoch.saturating_mul(10),
        fencing_token: spec.fencing_token,
        commit_receipt_ref: test_ref(&format!("raft-epoch-{}-{}", spec.membership_epoch, spec.placement_epoch)),
        active_nodes: spec.active_nodes.iter().map(|node| (*node).to_string()).collect(),
        unavailable_nodes: spec.unavailable_nodes.iter().map(|node| (*node).to_string()).collect(),
    }
}

#[test]
fn advisory_liveness_probes_authenticate_without_conferring_placement_authority() {
    let valid_notice = AdvisoryLivenessNotice {
        subject_node_id: "node-b".to_string(),
        reporter_node_id: "node-a".to_string(),
        class: FailureObservationClass::Suspected,
        observed_at_ticks: NOW,
        auth_status: ProbeAuthStatus::Authenticated,
        authority_class: EpochAuthorityClass::AdvisoryUncommitted,
    };
    assert!(admit_advisory_liveness_notice(&valid_notice).is_ok());

    // Advisory observation alone NEVER confers placement authority.
    assert_eq!(
        require_committed_placement_authority(valid_notice.authority_class),
        Err(EpochAuthorityIssue::UncommittedAdvisoryDenied)
    );
    assert!(require_committed_placement_authority(EpochAuthorityClass::RaftCommitted).is_ok());

    // Planted negative: unauthenticated, revoked, and overclaiming notices fail closed.
    let unauthenticated = AdvisoryLivenessNotice {
        auth_status: ProbeAuthStatus::Unauthenticated,
        ..valid_notice.clone()
    };
    assert_eq!(admit_advisory_liveness_notice(&unauthenticated), Err(EpochAuthorityIssue::UnauthenticatedProbe));

    let revoked = AdvisoryLivenessNotice {
        auth_status: ProbeAuthStatus::Revoked,
        ..valid_notice.clone()
    };
    assert_eq!(admit_advisory_liveness_notice(&revoked), Err(EpochAuthorityIssue::RevokedProbeSender));

    let overclaiming = AdvisoryLivenessNotice {
        authority_class: EpochAuthorityClass::RaftCommitted,
        ..valid_notice
    };
    assert_eq!(admit_advisory_liveness_notice(&overclaiming), Err(EpochAuthorityIssue::AdvisoryOverclaimsAuthority));
}

#[test]
fn committed_epoch_advances_monotonically_and_selects_generic_actor_owner_deterministically() {
    let e1 = committed_epoch(EpochSpec {
        membership_epoch: 1,
        placement_epoch: 1,
        fencing_token: 10,
        active_nodes: &["node-a", "node-b", "node-c"],
        unavailable_nodes: &[],
    });
    let e2 = committed_epoch(EpochSpec {
        membership_epoch: 2,
        placement_epoch: 2,
        fencing_token: 11,
        active_nodes: &["node-a", "node-c"],
        unavailable_nodes: &["node-b"],
    });

    assert!(validate_committed_epoch_token(&e1).is_ok());
    assert!(
        validate_committed_epoch_advance(CommittedEpochAdvance {
            previous: &e1,
            next: &e2
        })
        .is_ok()
    );

    // Deterministic generic owner selection excludes unavailable/excluded nodes.
    let actor_digest = test_ref("actor://orders/cart-42");
    let chosen_1 = select_deterministic_actor_owner(&e2, &actor_digest, &[]).expect("owner 1");
    let chosen_2 = select_deterministic_actor_owner(&e2, &actor_digest, &[]).expect("owner 2");
    assert_eq!(chosen_1, chosen_2);
    assert_ne!(chosen_1, "node-b");

    // Excluding node-a leaves node-c deterministically.
    let fallback = select_deterministic_actor_owner(&e2, &actor_digest, &["node-a"]).expect("fallback owner");
    assert_eq!(fallback, "node-c");

    // Planted negative: excluding all healthy nodes fails closed.
    assert_eq!(
        select_deterministic_actor_owner(&e2, &actor_digest, &["node-a", "node-c"]),
        Err(EpochAuthorityIssue::NoHealthyTargetNode)
    );

    // Planted negative: non-monotonic placement epoch fails closed.
    assert_eq!(
        validate_committed_epoch_advance(CommittedEpochAdvance {
            previous: &e2,
            next: &e1
        }),
        Err(EpochAuthorityIssue::NonMonotonicMembershipEpoch {
            current: 2,
            presented: 1,
        })
    );
}

#[test]
fn owner_incarnation_check_rejects_unavailable_owners_and_stale_fences() {
    let e2 = committed_epoch(EpochSpec {
        membership_epoch: 2,
        placement_epoch: 2,
        fencing_token: 11,
        active_nodes: &["node-a", "node-c"],
        unavailable_nodes: &["node-b"],
    });

    assert!(
        verify_committed_owner_incarnation(OwnerIncarnationCheck {
            token: &e2,
            owner_node: "node-c",
            expected_placement_epoch: 2,
            expected_incarnation_id: 2,
            presented_placement_epoch: 2,
            presented_incarnation_id: 2,
        })
        .is_ok()
    );

    // Planted negative: former owner marked unavailable in Raft epoch is denied.
    assert_eq!(
        verify_committed_owner_incarnation(OwnerIncarnationCheck {
            token: &e2,
            owner_node: "node-b",
            expected_placement_epoch: 2,
            expected_incarnation_id: 2,
            presented_placement_epoch: 2,
            presented_incarnation_id: 2,
        }),
        Err(EpochAuthorityIssue::NodeUnavailable {
            node_id: "node-b".to_string(),
        })
    );

    // Planted negative: stale incarnation is denied fail-closed.
    assert_eq!(
        verify_committed_owner_incarnation(OwnerIncarnationCheck {
            token: &e2,
            owner_node: "node-c",
            expected_placement_epoch: 2,
            expected_incarnation_id: 2,
            presented_placement_epoch: 2,
            presented_incarnation_id: 1,
        }),
        Err(EpochAuthorityIssue::StaleIncarnationFence {
            expected_epoch: 2,
            expected_incarnation: 2,
            actual_epoch: 2,
            actual_incarnation: 1,
        })
    );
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
            descriptor(DescriptorSpec {
                node_id: &format!("node-{i:04}"),
                zone: &format!("zone-{}", i % HEALTHY_ZONES),
                descriptor_label: &format!("descriptor-{i}"),
            })
        })
        .collect::<Vec<_>>();
    let degraded_index = descriptors.len();
    let degraded_node = format!("node-{degraded_index:04}");
    descriptors.push(descriptor(DescriptorSpec {
        node_id: &degraded_node,
        zone: "zone-3",
        descriptor_label: &format!("descriptor-{degraded_index}"),
    }));
    let view = view(&profile, &descriptors);
    let admitted = validate_membership_view(&profile, &view, &descriptors, NOW, &test_ref("compatibility-v1"))
        .expect("admitted membership view");
    let mut request = placement_request_with(&admitted, 4);
    request.requirements.allow_degraded = true;
    request.failure_observations = vec![observation(ObservationSpec {
        node_id: &degraded_node,
        class: FailureObservationClass::Unavailable,
        event_label: "unavailable-fourth-zone",
    })];

    let plan = triage::planned(plan_placement(&admitted, &request));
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
