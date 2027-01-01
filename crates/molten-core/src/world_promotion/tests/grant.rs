use super::super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

// r[verify molten.world_commit.promotion_authority_action_and_canonical_binding]
#[test]
fn deny_or_abandon_permit_cannot_authorize_rollout() {
    let plan = plan_rollout(&super::rollout_request()).expect("plan");
    let live = super::operator::predecessor_live(&plan);
    assert_eq!(validate_rollout_transaction(&plan, &super::operator::promote_facts(&plan), &live), Ok(()));
    let reservation_ref = plan.reservations[0].reservation_ref.clone();
    for target in [
        super::operator::deny_target(&plan),
        RolloutPermitTarget::PlanRetry {
            reservation_ref: reservation_ref.clone(),
            attempt_ref: super::operator::attempt_ref("attempt"),
        },
        RolloutPermitTarget::AbandonUncertain {
            reservation_ref: reservation_ref.clone(),
            attempt_ref: super::operator::attempt_ref("attempt"),
        },
    ] {
        // Issued at the promotion's predecessor generation, so only the action differs.
        let facts =
            super::operator::transaction_facts(&plan, super::operator::grant(&plan, plan.before.generation, target));
        assert_eq!(
            validate_rollout_transaction(&plan, &facts, &live),
            Err(vec![RolloutIssue::AuthorityActionMismatch])
        );
    }
    let other_candidate = RolloutPermitTarget::Promote {
        candidate_head: crate::world_commit::WorldCommitRef::new(super::reference("other-candidate"))
            .expect("candidate"),
    };
    let facts = super::operator::transaction_facts(
        &plan,
        super::operator::grant(&plan, plan.before.generation, other_candidate),
    );
    assert_eq!(validate_rollout_transaction(&plan, &facts, &live), Err(vec![RolloutIssue::AuthorityTargetMismatch]));
}

// r[verify molten.world_commit.promotion_authority_action_and_canonical_binding]
// r[verify molten.world_commit.promotion_atomic_dispatch_and_readback]
#[test]
fn rollout_permit_is_denied_when_expired_consumed_or_the_live_head_moved() {
    let plan = plan_rollout(&super::rollout_request()).expect("plan");
    let mut expired = super::operator::promote_facts(&plan);
    expired.observed_unix_seconds = super::operator::EXPIRES_AT;
    assert_eq!(
        validate_rollout_transaction(&plan, &expired, &super::operator::predecessor_live(&plan)),
        Err(vec![RolloutIssue::AuthorityExpired])
    );
    let consumed = RolloutLiveFacts {
        grant_nonce_consumed: true,
        ..super::operator::predecessor_live(&plan)
    };
    assert_eq!(
        validate_rollout_transaction(&plan, &super::operator::promote_facts(&plan), &consumed),
        Err(vec![RolloutIssue::AuthorityNonceConsumed])
    );
    // The live head read inside the write transaction, not an earlier observation, decides.
    assert_eq!(
        validate_rollout_transaction(
            &plan,
            &super::operator::promote_facts(&plan),
            &super::operator::promoted_live(&plan)
        ),
        Err(vec![RolloutIssue::AuthorityGenerationMismatch])
    );
}

// r[verify molten.world_promotion.transaction]
#[test]
fn intent_material_must_match_every_plan_intent_exactly() {
    let plan = plan_rollout(&super::rollout_request()).expect("plan");
    let mut reversed = plan.intents.clone();
    reversed.reverse();
    assert!(intent_material_matches(&plan, &reversed));

    assert!(!intent_material_matches(&plan, &plan.intents[..1]));
    let duplicated = vec![plan.intents[0].clone(), plan.intents[0].clone()];
    assert!(!intent_material_matches(&plan, &duplicated));
    let mut other_adapter = plan.intents.clone();
    other_adapter[0].adapter_ref = WorldPromotionAdapterRef::new(super::reference("other-adapter")).expect("adapter");
    assert!(!intent_material_matches(&plan, &other_adapter));
}

// r[verify molten.world_promotion.transaction]
#[test]
fn unavailable_intent_material_denies_the_transaction() {
    let plan = plan_rollout(&super::rollout_request()).expect("plan");
    let live = super::operator::predecessor_live(&plan);
    assert_eq!(validate_rollout_transaction(&plan, &super::operator::promote_facts(&plan), &live), Ok(()));
    let mut facts = super::operator::promote_facts(&plan);
    facts.intent_material_available = false;
    assert_eq!(
        validate_rollout_transaction(&plan, &facts, &live),
        Err(vec![RolloutIssue::IntentMaterialUnavailable])
    );
}

#[test]
fn permit_nonce_and_action_spellings_are_closed() {
    assert!(RolloutPermitNonce::new("ab").is_err());
    assert!(RolloutPermitNonce::new("G".repeat(64)).is_err());
    assert!(RolloutPermitNonce::new("a".repeat(64)).is_ok());
    for action in [
        RolloutPermitAction::Promote,
        RolloutPermitAction::DenyReservation,
        RolloutPermitAction::PlanRetry,
        RolloutPermitAction::AbandonUncertain,
    ] {
        assert_eq!(RolloutPermitAction::parse(action.as_str()), Some(action));
    }
    assert_eq!(RolloutPermitAction::parse("deny"), None);
}
