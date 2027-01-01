use super::super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

const OBSERVED_UNIX_SECONDS: u64 = 1_000;
pub(super) const EXPIRES_AT: u64 = 2_000;

fn nonce(label: &str) -> RolloutPermitNonce {
    RolloutPermitNonce::new(blake3::hash(label.as_bytes()).to_hex().to_string()).expect("nonce")
}

pub(super) fn grant(plan: &RolloutBlueprint, generation: u64, target: RolloutPermitTarget) -> RolloutPermit {
    RolloutPermit {
        branch_id: plan.after.branch_id.clone(),
        authority_ref: plan.authority_ref.clone(),
        policy_ref: plan.after.policy_ref.clone(),
        generation,
        admitted: true,
        target,
        nonce: nonce("grant"),
        expires_at: EXPIRES_AT,
    }
}

pub(super) fn deny_target(plan: &RolloutBlueprint) -> RolloutPermitTarget {
    RolloutPermitTarget::DenyReservation {
        reservation_ref: plan.reservations[0].reservation_ref.clone(),
    }
}

pub(super) fn attempt_ref(label: &str) -> WorldReleaseAttemptRef {
    WorldReleaseAttemptRef::new(super::reference(label)).expect("attempt")
}

fn promote_target(plan: &RolloutBlueprint) -> RolloutPermitTarget {
    RolloutPermitTarget::Promote {
        candidate_head: plan.after.head.clone(),
    }
}

/// The live facts right after the plan committed: the head is the plan's successor.
pub(super) fn promoted_live(plan: &RolloutBlueprint) -> RolloutLiveFacts {
    RolloutLiveFacts {
        head: Some(plan.after.clone()),
        grant_nonce_consumed: false,
    }
}

pub(super) fn predecessor_live(plan: &RolloutBlueprint) -> RolloutLiveFacts {
    RolloutLiveFacts {
        head: Some(plan.before.clone()),
        grant_nonce_consumed: false,
    }
}

fn check(
    plan: &RolloutBlueprint,
    grant: &RolloutPermit,
    requested: &RolloutPermitTarget,
    live: &RolloutLiveFacts,
    observed_unix_seconds: u64,
) -> Result<(), Vec<RolloutIssue>> {
    validate_admin_authority(RolloutAdminAuthorityInput {
        grant,
        requested,
        reservation: &plan.reservations[0],
        plan,
        live,
        observed_unix_seconds,
    })
}

pub(super) fn transaction_facts(plan: &RolloutBlueprint, grant: RolloutPermit) -> RolloutTransactionFacts {
    RolloutTransactionFacts {
        grant,
        observed_unix_seconds: OBSERVED_UNIX_SECONDS,
        intent_closure_complete: true,
        intent_material_available: true,
        reservation_refs: plan.reservations.iter().map(|reservation| reservation.reservation_ref.clone()).collect(),
    }
}

pub(super) fn promote_facts(plan: &RolloutBlueprint) -> RolloutTransactionFacts {
    transaction_facts(plan, grant(plan, plan.before.generation, promote_target(plan)))
}

// r[verify molten.world_promotion.reconciliation]
// r[verify molten.world_commit.promotion_authority_action_and_canonical_binding]
#[test]
fn current_admin_grant_admits_exactly_its_own_action_and_target() {
    let plan = plan_rollout(&super::rollout_request()).expect("plan");
    let live = promoted_live(&plan);
    let reservation_ref = plan.reservations[0].reservation_ref.clone();
    let targets = [
        deny_target(&plan),
        RolloutPermitTarget::PlanRetry {
            reservation_ref: reservation_ref.clone(),
            attempt_ref: attempt_ref("attempt"),
        },
        RolloutPermitTarget::AbandonUncertain {
            reservation_ref,
            attempt_ref: attempt_ref("attempt"),
        },
    ];
    for target in &targets {
        let operator = grant(&plan, plan.after.generation, target.clone());
        assert_eq!(check(&plan, &operator, target, &live, OBSERVED_UNIX_SECONDS), Ok(()));
        for other in targets.iter().filter(|other| *other != target) {
            assert_eq!(
                check(&plan, &operator, other, &live, OBSERVED_UNIX_SECONDS),
                Err(vec![RolloutIssue::AuthorityActionMismatch]),
                "a {:?} grant must not authorize {:?}",
                target.action(),
                other.action()
            );
        }
    }
}

// r[verify molten.world_commit.promotion_authority_action_and_canonical_binding]
#[test]
fn admin_grant_for_another_reservation_or_attempt_is_a_target_mismatch() {
    let plan = plan_rollout(&super::rollout_request()).expect("plan");
    let live = promoted_live(&plan);
    let foreign_reservation =
        WorldReleaseReservationRef::new(super::reference("other-reservation")).expect("reservation");
    let deny_other = grant(&plan, plan.after.generation, RolloutPermitTarget::DenyReservation {
        reservation_ref: foreign_reservation,
    });
    assert_eq!(
        check(&plan, &deny_other, &deny_target(&plan), &live, OBSERVED_UNIX_SECONDS),
        Err(vec![RolloutIssue::AuthorityTargetMismatch])
    );
    let reservation_ref = plan.reservations[0].reservation_ref.clone();
    let abandon_other = grant(&plan, plan.after.generation, RolloutPermitTarget::AbandonUncertain {
        reservation_ref: reservation_ref.clone(),
        attempt_ref: attempt_ref("other-attempt"),
    });
    let requested = RolloutPermitTarget::AbandonUncertain {
        reservation_ref,
        attempt_ref: attempt_ref("attempt"),
    };
    assert_eq!(
        check(&plan, &abandon_other, &requested, &live, OBSERVED_UNIX_SECONDS),
        Err(vec![RolloutIssue::AuthorityTargetMismatch])
    );
}

// r[verify molten.world_commit.promotion_authority_action_and_canonical_binding]
#[test]
fn expired_or_consumed_admin_grant_is_denied() {
    let plan = plan_rollout(&super::rollout_request()).expect("plan");
    let target = deny_target(&plan);
    let operator = grant(&plan, plan.after.generation, target.clone());
    let live = promoted_live(&plan);
    assert_eq!(check(&plan, &operator, &target, &live, EXPIRES_AT - 1), Ok(()));
    assert_eq!(check(&plan, &operator, &target, &live, EXPIRES_AT), Err(vec![RolloutIssue::AuthorityExpired]));
    let consumed = RolloutLiveFacts {
        grant_nonce_consumed: true,
        ..promoted_live(&plan)
    };
    assert_eq!(
        check(&plan, &operator, &target, &consumed, OBSERVED_UNIX_SECONDS),
        Err(vec![RolloutIssue::AuthorityNonceConsumed])
    );
}

// r[verify molten.world_commit.promotion_authority_action_and_canonical_binding]
#[test]
fn admin_grant_must_match_the_live_branch_head() {
    let plan = plan_rollout(&super::rollout_request()).expect("plan");
    let target = deny_target(&plan);
    let operator = grant(&plan, plan.after.generation, target.clone());

    // A later promotion advanced the branch: the grant at the reservation's generation is stale.
    let mut advanced = plan.after.clone();
    advanced.generation = plan.after.generation + 1;
    advanced.head = crate::world_commit::WorldCommitRef::new(super::reference("later-candidate")).expect("head");
    let advanced_live = RolloutLiveFacts {
        head: Some(advanced.clone()),
        grant_nonce_consumed: false,
    };
    assert_eq!(
        check(&plan, &operator, &target, &advanced_live, OBSERVED_UNIX_SECONDS),
        Err(vec![RolloutIssue::AuthorityGenerationMismatch])
    );
    // A grant issued at the live generation is current for the older reservation.
    let current = grant(&plan, advanced.generation, target.clone());
    assert_eq!(check(&plan, &current, &target, &advanced_live, OBSERVED_UNIX_SECONDS), Ok(()));

    let missing = RolloutLiveFacts {
        head: None,
        grant_nonce_consumed: false,
    };
    assert_eq!(
        check(&plan, &operator, &target, &missing, OBSERVED_UNIX_SECONDS),
        Err(vec![RolloutIssue::AuthorityHeadStale])
    );

    let mut repoliced = plan.after.clone();
    repoliced.policy_ref = crate::world_head::WorldHeadPolicyRef::new(super::reference("live-policy")).expect("policy");
    let repoliced_live = RolloutLiveFacts {
        head: Some(repoliced),
        grant_nonce_consumed: false,
    };
    assert_eq!(
        check(&plan, &operator, &target, &repoliced_live, OBSERVED_UNIX_SECONDS),
        Err(vec![RolloutIssue::AuthorityPolicyMismatch])
    );
}

// r[verify molten.world_promotion.reconciliation]
#[test]
fn stale_revoked_or_foreign_admin_authority_is_denied() {
    let plan = plan_rollout(&super::rollout_request()).expect("plan");
    let target = deny_target(&plan);
    let live = promoted_live(&plan);
    let operator = || grant(&plan, plan.after.generation, target.clone());

    let mut revoked = operator();
    revoked.admitted = false;
    assert_eq!(
        check(&plan, &revoked, &target, &live, OBSERVED_UNIX_SECONDS),
        Err(vec![RolloutIssue::AuthorityDenied])
    );

    let mut stale = operator();
    stale.generation = plan.before.generation;
    assert_eq!(
        check(&plan, &stale, &target, &live, OBSERVED_UNIX_SECONDS),
        Err(vec![RolloutIssue::AuthorityGenerationMismatch])
    );

    let mut foreign = operator();
    foreign.authority_ref = WorldPromotionAuthorityRef::new(super::reference("other-authority")).expect("authority");
    assert_eq!(
        check(&plan, &foreign, &target, &live, OBSERVED_UNIX_SECONDS),
        Err(vec![RolloutIssue::AuthorityDenied])
    );

    let mut other_branch = operator();
    other_branch.branch_id = crate::world_head::TipBranchId::new("other").expect("branch");
    assert_eq!(
        check(&plan, &other_branch, &target, &live, OBSERVED_UNIX_SECONDS),
        Err(vec![RolloutIssue::AuthorityDenied])
    );

    let mut other_policy = operator();
    other_policy.policy_ref =
        crate::world_head::WorldHeadPolicyRef::new(super::reference("other-policy")).expect("policy");
    assert_eq!(
        check(&plan, &other_policy, &target, &live, OBSERVED_UNIX_SECONDS),
        Err(vec![RolloutIssue::AuthorityPolicyMismatch])
    );

    let mut other_plan_request = super::rollout_request();
    other_plan_request.operation_ref =
        WorldPromotionOperationRef::new(super::reference("other-operation")).expect("operation");
    let other_plan = plan_rollout(&other_plan_request).expect("other plan");
    assert_eq!(
        validate_admin_authority(RolloutAdminAuthorityInput {
            grant: &operator(),
            requested: &target,
            reservation: &plan.reservations[0],
            plan: &other_plan,
            live: &live,
            observed_unix_seconds: OBSERVED_UNIX_SECONDS,
        }),
        Err(vec![RolloutIssue::ReservationSetMismatch])
    );
}
