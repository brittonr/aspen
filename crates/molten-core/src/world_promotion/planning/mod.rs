use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

pub(in crate::world_promotion) mod transaction;

const PROMOTION_PLAN_CONTEXT: &str = "onixresearch.molten.world-promotion.plan.v1";
const RELEASE_RESERVATION_CONTEXT: &str = "onixresearch.molten.world-promotion.reservation.v1";
pub(super) const TRANSACTION_ATTEMPT_CONTEXT: &str = "onixresearch.molten.world-promotion.transaction-attempt.v1";

// r[impl molten.world_promotion.plan]
// r[impl molten.world_promotion.transaction]
pub fn plan_rollout(request: &RolloutRequest) -> Result<RolloutBlueprint, Vec<RolloutIssue>> {
    let mut issues = validate_request(request);
    if !issues.is_empty() {
        issues.sort();
        issues.dedup();
        return Err(issues);
    }
    let successor_generation =
        request.expected_generation.checked_add(1).ok_or_else(|| vec![RolloutIssue::GenerationOverflow])?;
    let mut intents = request.intents.clone();
    intents.sort_by(|left, right| left.intent_ref.cmp(&right.intent_ref));
    let identity = rollout_digest(request, &intents, successor_generation)?;
    let plan_ref = identify_rollout(request, &intents)?;
    let mut reservations = intents
        .iter()
        .filter(|intent| intent.release_class == Some(RolloutIntentReleaseClass::Release))
        .map(|intent| release_reservation(request, &plan_ref, successor_generation, intent))
        .collect::<Result<Vec<_>, _>>()?;
    reservations.sort_by(|left, right| left.reservation_ref.cmp(&right.reservation_ref));
    if reservations.len() > request.bounds.max_reservations {
        return Err(vec![RolloutIssue::ReservationLimitExceeded]);
    }
    let before = crate::world_head::TipState {
        branch_id: request.branch_id.clone(),
        branch_class: request.branch_class,
        head: request.expected_head.clone(),
        generation: request.expected_generation,
        policy_ref: request.policy_ref.clone(),
    };
    let after = crate::world_head::TipState {
        branch_id: request.branch_id.clone(),
        branch_class: crate::world_head::TipBranchClass::Release,
        head: request.candidate_head.clone(),
        generation: successor_generation,
        policy_ref: request.policy_ref.clone(),
    };
    let transaction = transaction::transactional_plan(request, &plan_ref, &reservations, successor_generation)?;
    debug_assert_eq!(after.generation, before.generation.saturating_add(1));
    debug_assert!(reservations.len() <= request.bounds.max_reservations);
    Ok(RolloutBlueprint {
        plan_ref,
        operation_ref: request.operation_ref.clone(),
        identity,
        authority_ref: request.authority.authority_ref.clone(),
        before,
        after,
        intents,
        reservations,
        transaction,
        external_effects_completed: false,
        non_claims: rollout_non_claims(),
    })
}

/// Decides one promotion transaction against the facts the store read inside its write
/// transaction (`live`) and the verified grant and material facts the shell observed.
///
/// The grant must authorize exactly `Promote` of this plan's candidate head at the predecessor
/// generation, be admitted, unexpired and unconsumed, and match the plan's branch, authority and
/// policy.
// r[impl molten.world_commit.promotion_authority_action_and_canonical_binding]
// r[impl molten.world_commit.promotion_atomic_dispatch_and_readback]
pub fn validate_rollout_transaction(
    plan: &RolloutBlueprint,
    facts: &RolloutTransactionFacts,
    live: &RolloutLiveFacts,
) -> Result<(), Vec<RolloutIssue>> {
    let mut issues = Vec::with_capacity(MAX_WORLD_PROMOTION_DIAGNOSTICS);
    if live.head.as_ref() != Some(&plan.before) {
        issues.push(RolloutIssue::AuthorityGenerationMismatch);
    }
    let expected = RolloutPermitTarget::Promote {
        candidate_head: plan.after.head.clone(),
    };
    super::operator::push_grant_issues(&facts.grant, &expected, live, facts.observed_unix_seconds, &mut issues);
    if facts.grant.branch_id != plan.before.branch_id || facts.grant.authority_ref != plan.authority_ref {
        issues.push(RolloutIssue::AuthorityDenied);
    }
    if facts.grant.generation != plan.before.generation {
        issues.push(RolloutIssue::AuthorityGenerationMismatch);
    }
    if facts.grant.policy_ref != plan.after.policy_ref {
        issues.push(RolloutIssue::AuthorityPolicyMismatch);
    }
    if !facts.intent_closure_complete {
        issues.push(RolloutIssue::IntentClosureIncomplete);
    }
    if !facts.intent_material_available {
        issues.push(RolloutIssue::IntentMaterialUnavailable);
    }
    if validate_reservation_set(plan, &facts.reservation_refs).is_err() {
        issues.push(RolloutIssue::ReservationSetMismatch);
    }
    if issues.is_empty() {
        debug_assert_eq!(live.head.as_ref(), Some(&plan.before));
        debug_assert_eq!(facts.grant.generation, plan.before.generation);
        Ok(())
    } else {
        issues.sort();
        issues.dedup();
        Err(issues)
    }
}

pub fn validate_reservation_set(
    plan: &RolloutBlueprint,
    observed: &[WorldReleaseReservationRef],
) -> Result<(), RolloutIssue> {
    let mut expected =
        plan.reservations.iter().map(|reservation| reservation.reservation_ref.clone()).collect::<Vec<_>>();
    let mut observed = observed.to_vec();
    expected.sort();
    observed.sort();
    if expected == observed {
        Ok(())
    } else {
        Err(RolloutIssue::ReservationSetMismatch)
    }
}

fn validate_request(request: &RolloutRequest) -> Vec<RolloutIssue> {
    let mut issues = Vec::with_capacity(MAX_WORLD_PROMOTION_DIAGNOSTICS);
    if request.bounds.max_intents == 0
        || request.bounds.max_intents > MAX_WORLD_PROMOTION_INTENTS
        || request.bounds.max_reservations > request.bounds.max_intents
    {
        issues.push(RolloutIssue::InvalidBounds);
    }
    if request.intents.len() > request.bounds.max_intents {
        issues.push(RolloutIssue::IntentLimitExceeded);
    }
    if !request.intent_closure_complete {
        issues.push(RolloutIssue::IntentClosureIncomplete);
    }
    if request.simulation_only {
        issues.push(RolloutIssue::SimulationBranchDenied);
    }
    if request.branch_class != crate::world_head::TipBranchClass::Candidate {
        issues.push(RolloutIssue::BranchClassDenied);
    }
    if request.expected_head == request.candidate_head {
        issues.push(RolloutIssue::CandidateEqualsActive);
    }
    if !request.authority.admitted {
        issues.push(RolloutIssue::AuthorityDenied);
    }
    if request.authority.policy_ref != request.policy_ref {
        issues.push(RolloutIssue::AuthorityPolicyMismatch);
    }
    if request.authority.observed_generation != request.expected_generation {
        issues.push(RolloutIssue::AuthorityGenerationMismatch);
    }
    validate_intents(&request.intents, &mut issues);
    debug_assert!(request.authority.admitted || !issues.is_empty());
    debug_assert!(request.expected_head != request.candidate_head || !issues.is_empty());
    issues
}

fn validate_intents(intents: &[RolloutEffectIntent], issues: &mut Vec<RolloutIssue>) {
    let mut intent_refs = alloc::collections::BTreeSet::new();
    let mut semantic_refs = alloc::collections::BTreeSet::new();
    for intent in intents {
        validate_intent_entry(intent, &mut intent_refs, &mut semantic_refs, issues);
    }
}

fn validate_intent_entry<'a>(
    intent: &'a RolloutEffectIntent,
    intent_refs: &mut alloc::collections::BTreeSet<&'a str>,
    semantic_refs: &mut alloc::collections::BTreeSet<&'a str>,
    issues: &mut impl crate::accumulate::VecSink<RolloutIssue>,
) {
    if !intent_refs.insert(intent.intent_ref.as_str()) {
        issues.push_item(RolloutIssue::DuplicateIntent(intent.intent_ref.as_str().to_string()));
    }
    if !semantic_refs.insert(intent.semantic_ref.as_str()) {
        issues.push_item(RolloutIssue::DuplicateSemanticIntent(intent.semantic_ref.as_str().to_string()));
    }
    if intent.release_class.is_none() {
        issues.push_item(RolloutIssue::IntentUnclassified(intent.intent_ref.as_str().to_string()));
    }
}

fn identify_rollout(
    request: &RolloutRequest,
    intents: &[RolloutEffectIntent],
) -> Result<WorldPromotionPlanRef, Vec<RolloutIssue>> {
    let mut hasher = blake3::Hasher::new_derive_key(PROMOTION_PLAN_CONTEXT);
    update(&mut hasher, request.operation_ref.as_str())?;
    update(&mut hasher, request.branch_id.as_str())?;
    update(&mut hasher, request.branch_class.as_str())?;
    update(&mut hasher, request.expected_head.as_str())?;
    update(&mut hasher, request.candidate_head.as_str())?;
    hasher.update(&request.expected_generation.to_be_bytes());
    update(&mut hasher, request.policy_ref.as_str())?;
    update(&mut hasher, request.authority.authority_ref.as_str())?;
    for intent in intents {
        hash_rollout_intent(&mut hasher, intent)?;
    }
    WorldPromotionPlanRef::new(format!("blake3:{}", hasher.finalize().to_hex()))
        .map_err(|error| vec![RolloutIssue::TransactionalMapping(format!("{error:?}"))])
}

fn hash_rollout_intent(hasher: &mut blake3::Hasher, intent: &RolloutEffectIntent) -> Result<(), Vec<RolloutIssue>> {
    update(hasher, intent.intent_ref.as_str())?;
    update(hasher, intent.semantic_ref.as_str())?;
    update(hasher, intent.handler_ref.as_str())?;
    update(hasher, intent.adapter_ref.as_str())?;
    let release_class = intent
        .release_class
        .ok_or_else(|| vec![RolloutIssue::IntentUnclassified(intent.intent_ref.as_str().to_string())])?;
    update(hasher, release_class.as_str())
}

fn release_reservation(
    request: &RolloutRequest,
    plan_ref: &WorldPromotionPlanRef,
    generation: u64,
    intent: &RolloutEffectIntent,
) -> Result<RolloutReleaseReservation, Vec<RolloutIssue>> {
    let reservation_ref = derived_reference(RELEASE_RESERVATION_CONTEXT, &[
        plan_ref.as_str(),
        request.operation_ref.as_str(),
        request.candidate_head.as_str(),
        intent.intent_ref.as_str(),
        intent.semantic_ref.as_str(),
    ])?;
    let reservation_ref = WorldReleaseReservationRef::new(reservation_ref)
        .map_err(|error| vec![RolloutIssue::TransactionalMapping(format!("{error:?}"))])?;
    debug_assert!(reservation_ref.as_str().starts_with("blake3:"));
    debug_assert_eq!(reservation_ref.as_str().len(), 71);
    Ok(RolloutReleaseReservation {
        reservation_ref,
        promotion_ref: plan_ref.clone(),
        operation_ref: request.operation_ref.clone(),
        candidate_head: request.candidate_head.clone(),
        intent_ref: intent.intent_ref.clone(),
        semantic_ref: intent.semantic_ref.clone(),
        handler_ref: intent.handler_ref.clone(),
        adapter_ref: intent.adapter_ref.clone(),
        generation,
        state: RolloutReleaseState::Planned,
    })
}

pub(super) fn expected_attempt_ref(
    reservation: &RolloutReleaseReservation,
) -> Result<WorldReleaseAttemptRef, Vec<RolloutIssue>> {
    WorldReleaseAttemptRef::new(derived_reference(TRANSACTION_ATTEMPT_CONTEXT, &[
        reservation.reservation_ref.as_str(),
        reservation.operation_ref.as_str(),
    ])?)
    .map_err(|error| vec![RolloutIssue::TransactionalMapping(format!("{error:?}"))])
}

fn derived_reference(context: &str, fields: &[&str]) -> Result<String, Vec<RolloutIssue>> {
    let mut hasher = blake3::Hasher::new_derive_key(context);
    for field in fields {
        update(&mut hasher, field)?;
    }
    Ok(format!("blake3:{}", hasher.finalize().to_hex()))
}

fn update(hasher: &mut blake3::Hasher, value: &str) -> Result<(), Vec<RolloutIssue>> {
    let len_bytes =
        u64::try_from(value.len()).map_err(|_| vec![RolloutIssue::TransactionalMapping("frame-length".to_string())])?;
    hasher.update(&len_bytes.to_be_bytes());
    hasher.update(value.as_bytes());
    Ok(())
}
