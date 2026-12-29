//! Positive and planted negative verification tests for advisory-vs-committed
//! epoch separation, generic deterministic actor owner selection, and incarnation fencing.
//!
//! r[verify molten.fabric_membership.live_liveness_and_epoch_placement]

use super::*;

fn committed_epoch(
    membership_epoch: u64,
    placement_epoch: u64,
    fencing_token: u64,
    active_nodes: &[&str],
    unavailable_nodes: &[&str],
) -> CommittedEpochToken {
    CommittedEpochToken {
        schema: COMMITTED_EPOCH_TOKEN_SCHEMA.to_string(),
        membership_epoch,
        placement_epoch,
        raft_term: 3,
        raft_log_index: placement_epoch.saturating_mul(10),
        fencing_token,
        commit_receipt_ref: test_ref(&format!("raft-epoch-{membership_epoch}-{placement_epoch}")),
        active_nodes: active_nodes.iter().map(|node| (*node).to_string()).collect(),
        unavailable_nodes: unavailable_nodes.iter().map(|node| (*node).to_string()).collect(),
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
    let e1 = committed_epoch(1, 1, 10, &["node-a", "node-b", "node-c"], &[]);
    let e2 = committed_epoch(2, 2, 11, &["node-a", "node-c"], &["node-b"]);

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
    let e2 = committed_epoch(2, 2, 11, &["node-a", "node-c"], &["node-b"]);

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
