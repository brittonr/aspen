#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

pub fn plan_tip_transition(request: &super::TipPlanRequest) -> super::TipDecision {
    let mut issues = super::admission::validate_request(request);
    let history = match super::choregraph::build_history(
        &request.history,
        &request.policy.policy_ref,
        &request.bounds,
        &super::adapter::ChoregraphHistoryBridge,
    ) {
        Ok(history) => Some(history),
        Err(history_issues) => {
            issues.extend(history_issues);
            None
        }
    };
    if !issues.is_empty() {
        issues.sort();
        issues.dedup();
        return super::TipDecision::Denied(issues);
    }
    let Some(history) = history else {
        return super::TipDecision::Denied(vec![super::TipError::ChoregraphDenied]);
    };
    let Some(successor_event) = history.events.get(&request.claim.successor_head).copied() else {
        return super::TipDecision::Denied(vec![super::TipError::SuccessorMissing]);
    };

    let currentness = if request.currentness.independent_ref.is_some() {
        super::TipCurrentnessClass::IndependentObservation
    } else {
        super::TipCurrentnessClass::RelativeToObservedStore
    };
    let after = super::TipState {
        branch_id: request.claim.branch_id.clone(),
        branch_class: request.claim.branch_class,
        head: request.claim.successor_head.clone(),
        generation: request.claim.successor_generation,
        policy_ref: request.claim.policy_ref.clone(),
    };
    debug_assert!(issues.is_empty());
    debug_assert_eq!(after.head, request.claim.successor_head);

    if request.claim.purpose == super::TipPurpose::Create {
        return super::TipDecision::Admitted(super::TipTransitionPlan {
            claim_ref: request.claim_ref.clone(),
            before: None,
            after,
            choregraph_before_identity: None,
            choregraph_after_identity: successor_event.to_string(),
            currentness,
        });
    }

    plan_advance_transition(request, &history, successor_event, after, currentness)
}

fn plan_advance_transition(
    request: &super::TipPlanRequest,
    history: &super::choregraph::HistoryTipHistory,
    successor_event: choregraph_history::identity::EventId,
    after: super::TipState,
    currentness: super::TipCurrentnessClass,
) -> super::TipDecision {
    let Some(current) = request.current.as_ref() else {
        return super::TipDecision::Denied(vec![super::TipError::CurrentHeadRequired]);
    };
    let Some(current_event) = history.events.get(&current.head).copied() else {
        return super::TipDecision::Denied(vec![super::TipError::ExpectedHistoryHeadMissing]);
    };
    let branch = choregraph_history::refs::BranchRef {
        name: current.branch_id.as_str().to_string(),
        head: current_event,
        generation: current.generation,
    };
    let Ok(mutation) = choregraph_history::refs::plan_branch_advance(
        &history.graph,
        &branch,
        request.claim.expected_generation,
        current_event,
        successor_event,
    ) else {
        return super::TipDecision::Denied(vec![super::TipError::ChoregraphDenied]);
    };
    if mutation.after.generation != request.claim.successor_generation {
        return super::TipDecision::Denied(vec![super::TipError::SkippedGeneration]);
    }
    debug_assert_eq!(mutation.after.generation, request.claim.successor_generation);
    debug_assert_eq!(after.branch_id, current.branch_id);
    super::TipDecision::Admitted(super::TipTransitionPlan {
        claim_ref: request.claim_ref.clone(),
        before: Some(current.clone()),
        after,
        choregraph_before_identity: Some(mutation.before.head.to_string()),
        choregraph_after_identity: mutation.after.head.to_string(),
        currentness,
    })
}
