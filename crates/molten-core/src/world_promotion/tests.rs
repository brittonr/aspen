use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

const CURRENT_GENERATION: u64 = 1;
const EXPECTED_RESERVATIONS: usize = 1;

mod grant;
mod observation;
mod operator;

// r[verify molten.world_promotion.plan]
// r[verify molten.world_promotion.transaction]
#[test]
fn complete_rollout_is_stable_and_binds_one_atomic_reservation_set() {
    let request = rollout_request();
    let first = plan_rollout(&request).expect("promotion plan");
    let repeated = plan_rollout(&request).expect("repeated promotion plan");
    assert_eq!(first, repeated);
    assert_eq!(first.reservations.len(), EXPECTED_RESERVATIONS);
    assert_eq!(first.after.branch_class, crate::world_head::TipBranchClass::Release);
    assert_eq!(first.after.generation, CURRENT_GENERATION + 1);
    assert!(!first.external_effects_completed);
    let refs = first.reservations.iter().map(|reservation| reservation.reservation_ref.clone()).collect::<Vec<_>>();
    assert_eq!(validate_reservation_set(&first, &refs), Ok(()));
    assert_eq!(first.transaction.release_operations.len(), EXPECTED_RESERVATIONS);
}

// r[verify molten.world_promotion.verification]
#[test]
fn incomplete_stale_simulated_and_duplicate_inputs_fail_closed() {
    let mut incomplete = rollout_request();
    incomplete.intent_closure_complete = false;
    assert!(matches!(
        plan_rollout(&incomplete),
        Err(issues) if issues.contains(&RolloutIssue::IntentClosureIncomplete)
    ));

    let mut unclassified = rollout_request();
    unclassified.intents[0].release_class = None;
    assert!(matches!(
        plan_rollout(&unclassified),
        Err(issues) if issues.iter().any(|issue| matches!(issue, RolloutIssue::IntentUnclassified(_)))
    ));

    let mut simulated = rollout_request();
    simulated.simulation_only = true;
    assert!(matches!(
        plan_rollout(&simulated),
        Err(issues) if issues.contains(&RolloutIssue::SimulationBranchDenied)
    ));

    let mut denied = rollout_request();
    denied.authority.admitted = false;
    assert!(matches!(
        plan_rollout(&denied),
        Err(issues) if issues.contains(&RolloutIssue::AuthorityDenied)
    ));

    let mut duplicate = rollout_request();
    duplicate.intents.push(duplicate.intents[0].clone());
    assert!(matches!(
        plan_rollout(&duplicate),
        Err(issues) if issues.iter().any(|issue| matches!(issue, RolloutIssue::DuplicateIntent(_)))
    ));

    let plan = plan_rollout(&rollout_request()).expect("promotion plan");
    assert_eq!(validate_reservation_set(&plan, &[]), Err(RolloutIssue::ReservationSetMismatch));
}

// r[verify molten.world_promotion.dispatch]
#[test]
fn dispatch_rechecks_current_facts_and_keeps_retry_identity_stable() {
    let plan = plan_rollout(&rollout_request()).expect("promotion plan");
    let mut reservation = plan.reservations[0].clone();
    reservation.state = RolloutReleaseState::Committed;
    let attempt_ref = super::planning::expected_attempt_ref(&reservation).expect("attempt ref");
    let dispatch = plan_rollout_send(&plan, &reservation, &dispatch_facts(), &attempt_ref).expect("dispatch plan");
    assert!(dispatch.dispatch_authorized);
    assert_eq!(dispatch.idempotency_ref, reservation.reservation_ref);

    let uncertain = classify_attempt_observation(&dispatch, RolloutAttemptObservation::Unknown);
    assert_eq!(uncertain.state, RolloutReleaseState::Uncertain);

    let duplicate_observation =
        WorldReleaseObservationRef::new(reference("duplicate-observation")).expect("observation ref");
    let duplicate =
        classify_attempt_observation(&dispatch, RolloutAttemptObservation::Duplicate(duplicate_observation.clone()));
    assert_eq!(duplicate.state, RolloutReleaseState::Uncertain);
    assert_eq!(duplicate.observation_ref, Some(duplicate_observation));
    assert!(!duplicate.external_completion_proven);
    assert_eq!(acknowledge_attempt(&duplicate), Err(RolloutIssue::ReservationNotCommitted));

    let conflict_observation =
        WorldReleaseObservationRef::new(reference("conflict-observation")).expect("observation ref");
    let conflict =
        classify_attempt_observation(&dispatch, RolloutAttemptObservation::Conflict(conflict_observation.clone()));
    assert_eq!(conflict.state, RolloutReleaseState::Conflict);
    assert_eq!(conflict.observation_ref, Some(conflict_observation));
    assert!(!conflict.external_completion_proven);

    let next_attempt = WorldReleaseAttemptRef::new(reference("retry-attempt")).expect("retry ref");
    assert!(matches!(
        plan_rollout_retry(&plan, &reservation, &uncertain, next_attempt.clone(), DuplicateRiskAck::Missing),
        Err(issues) if issues.contains(&RolloutIssue::RetryAcknowledgementRequired)
    ));
    let retry = plan_rollout_retry(&plan, &reservation, &uncertain, next_attempt, DuplicateRiskAck::Accepted)
        .expect("acknowledged retry");
    assert!(retry.same_logical_release);
    assert!(!retry.external_completion_proven);
}

#[test]
fn denied_after_rollout_blocks_dispatch_without_rewriting_the_candidate() {
    let plan = plan_rollout(&rollout_request()).expect("promotion plan");
    let mut reservation = plan.reservations[0].clone();
    reservation.state = RolloutReleaseState::Committed;
    let attempt_ref = super::planning::expected_attempt_ref(&reservation).expect("attempt ref");
    let mut denied = dispatch_facts();
    denied.capability_admitted = false;
    assert!(matches!(
        plan_rollout_send(&plan, &reservation, &denied, &attempt_ref),
        Err(issues) if issues.contains(&RolloutIssue::DispatchCapabilityDenied)
    ));
    let blocked = blocked_reservation(&reservation);
    assert_eq!(blocked.state, RolloutReleaseState::Blocked);
    assert_eq!(plan.after.head, rollout_request().candidate_head);
}

// r[verify molten.world_promotion.reconciliation]
#[test]
fn uncertain_publication_requires_readback_before_dispatch_eligibility() {
    let plan = plan_rollout(&rollout_request()).expect("promotion plan");
    let uncertain =
        classify_rollout_commit(&plan, &RolloutCommitObservation::OutcomeUnknown).expect("uncertain classification");
    assert!(!uncertain.dispatch_eligible);
    assert!(!uncertain.mutation_authorized_by_evidence);
    let reconciled = reconcile_rollout_read_back(&plan, &uncertain, &RolloutReadBackObservation::Reservation)
        .expect("reservation readback");
    assert!(reconciled.dispatch_eligible);

    let conflicting = classify_rollout_commit(&plan, &RolloutCommitObservation::NotApplied {
        current_head: commit("foreign-head"),
        current_generation: CURRENT_GENERATION + 1,
    })
    .expect("conflicting classification");
    assert!(!conflicting.dispatch_eligible);
}

// r[verify molten.world_promotion.dispatch]
#[test]
fn failed_observation_has_failed_outcome_and_is_not_acknowledgeable() {
    let plan = plan_rollout(&rollout_request()).expect("promotion plan");
    let mut reservation = plan.reservations[0].clone();
    reservation.state = RolloutReleaseState::Committed;
    let attempt_ref = super::planning::expected_attempt_ref(&reservation).expect("attempt ref");
    let dispatch = plan_rollout_send(&plan, &reservation, &dispatch_facts(), &attempt_ref).expect("dispatch plan");
    let failed_observation = WorldReleaseObservationRef::new(reference("failed-observation")).expect("observation ref");
    let failed = classify_attempt_observation(&dispatch, RolloutAttemptObservation::Failed(failed_observation));
    assert_eq!(failed.state, RolloutReleaseState::Observed);
    assert_eq!(failed.outcome, RolloutAttemptOutcome::Failed);
    assert!(!failed.external_completion_proven);
    assert_eq!(acknowledge_attempt(&failed), Err(RolloutIssue::ReservationNotCommitted));
}

fn rollout_request() -> RolloutRequest {
    RolloutRequest {
        operation_ref: WorldPromotionOperationRef::new(reference("promotion-operation")).expect("operation ref"),
        branch_id: crate::world_head::TipBranchId::new("release").expect("branch"),
        branch_class: crate::world_head::TipBranchClass::Candidate,
        expected_head: commit("active"),
        candidate_head: commit("candidate"),
        expected_generation: CURRENT_GENERATION,
        policy_ref: crate::world_head::WorldHeadPolicyRef::new(reference("promotion-policy")).expect("policy ref"),
        authority: RolloutAuthorityObservation {
            authority_ref: WorldPromotionAuthorityRef::new(reference("promotion-authority")).expect("authority ref"),
            policy_ref: crate::world_head::WorldHeadPolicyRef::new(reference("promotion-policy")).expect("policy ref"),
            observed_generation: CURRENT_GENERATION,
            admitted: true,
        },
        intent_closure_complete: true,
        simulation_only: false,
        intents: vec![
            intent("release", RolloutIntentReleaseClass::Release),
            intent("retain", RolloutIntentReleaseClass::Retain),
        ],
        bounds: RolloutBounds::standard(),
    }
}

fn intent(label: &str, class: RolloutIntentReleaseClass) -> RolloutEffectIntent {
    RolloutEffectIntent {
        intent_ref: WorldEffectIntentRef::new(reference(&format!("intent:{label}"))).expect("intent ref"),
        semantic_ref: WorldSemanticIntentRef::new(reference(&format!("semantic:{label}"))).expect("semantic ref"),
        handler_ref: WorldPromotionHandlerRef::new(reference(&format!("handler:{label}"))).expect("handler ref"),
        adapter_ref: WorldPromotionAdapterRef::new(reference(&format!("adapter:{label}"))).expect("adapter ref"),
        release_class: Some(class),
    }
}

fn dispatch_facts() -> RolloutSendFacts {
    RolloutSendFacts {
        observed_generation: CURRENT_GENERATION + 1,
        authority_admitted: true,
        policy_admitted: true,
        capability_admitted: true,
        handler_matches: true,
        adapter_matches: true,
    }
}

fn commit(label: &str) -> crate::world_commit::WorldCommitRef {
    crate::world_commit::WorldCommitRef::new(reference(label)).expect("commit ref")
}

fn reference(label: &str) -> String {
    format!("blake3:{}", blake3::hash(label.as_bytes()).to_hex())
}

// r[verify molten.promotion_identity.roles]
#[test]
fn rollout_plan_carries_all_four_identity_roles() {
    let request = rollout_request();
    let plan = plan_rollout(&request).expect("promotion plan");
    let identity = &plan.identity;
    assert_eq!(identity.operation_ref, request.operation_ref);
    assert!(identity.canonical_request_ref.as_str().starts_with("blake3:"));
    assert!(identity.attempt_ref.as_str().starts_with("blake3:"));
    assert_eq!(identity.generation, CURRENT_GENERATION + 1);
    assert_ne!(identity.attempt_ref.as_str(), request.operation_ref.as_str());
    let repeated = plan_rollout(&request).expect("repeated plan");
    assert_eq!(repeated.identity, *identity);
}

// r[verify molten.promotion_identity.request_binding]
#[test]
fn rollout_retry_rejects_incompatible_request_parameters() {
    let request = rollout_request();
    let original = plan_rollout(&request).expect("plan").identity;
    assert_eq!(evaluate_rollout_retry(&original, None), RolloutRetryDecision::New);
    assert_eq!(evaluate_rollout_retry(&original, Some(&original)), RolloutRetryDecision::Replay);

    let mut changed = request.clone();
    changed.candidate_head = commit("other-candidate");
    let incompatible = plan_rollout(&changed).expect("changed plan").identity;
    assert_eq!(incompatible.operation_ref, original.operation_ref);
    assert_ne!(incompatible.canonical_request_ref, original.canonical_request_ref);
    assert_eq!(evaluate_rollout_retry(&incompatible, Some(&original)), RolloutRetryDecision::IncompatibleRequest);
}

// r[verify molten.promotion_identity.no_payload_merge]
// r[verify molten.promotion_identity.validation]
#[test]
fn distinct_logical_operations_with_equal_payloads_never_merge() {
    let first = rollout_request();
    let mut second = first.clone();
    second.operation_ref =
        WorldPromotionOperationRef::new(reference("other-promotion-operation")).expect("operation ref");
    let first_plan = plan_rollout(&first).expect("first plan");
    let second_plan = plan_rollout(&second).expect("second plan");
    assert_eq!(first_plan.identity.canonical_request_ref, second_plan.identity.canonical_request_ref);
    assert_ne!(first_plan.identity.operation_ref, second_plan.identity.operation_ref);
    assert_eq!(evaluate_rollout_retry(&second_plan.identity, Some(&first_plan.identity)), RolloutRetryDecision::New);
    assert_ne!(first_plan.plan_ref, second_plan.plan_ref);
}
