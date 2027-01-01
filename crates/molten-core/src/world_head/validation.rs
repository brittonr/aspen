#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

pub fn plan_world_head_transition(request: &super::WorldHeadPlanRequest) -> super::WorldHeadDecision {
    let mut issues = super::admission::validate_request(request);
    let history = match super::choregraph::build_choregraph_history(
        &request.history,
        &request.policy.policy_ref,
        &request.bounds,
        &super::adapter::ChoregraphHistoryAdapter,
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
        return super::WorldHeadDecision::Denied(issues);
    }
    let Some(history) = history else {
        return super::WorldHeadDecision::Denied(vec![super::WorldHeadIssue::ChoregraphDenied]);
    };
    let Some(successor_event) = history.events.get(&request.claim.successor_head).copied() else {
        return super::WorldHeadDecision::Denied(vec![super::WorldHeadIssue::SuccessorMissing]);
    };

    let currentness = if request.currentness.independent_ref.is_some() {
        super::WorldHeadCurrentnessClass::IndependentObservation
    } else {
        super::WorldHeadCurrentnessClass::RelativeToObservedStore
    };
    let after = super::WorldHeadState {
        branch_id: request.claim.branch_id.clone(),
        branch_class: request.claim.branch_class,
        head: request.claim.successor_head.clone(),
        generation: request.claim.successor_generation,
        policy_ref: request.claim.policy_ref.clone(),
    };

    if request.claim.purpose == super::WorldHeadPurpose::Create {
        return super::WorldHeadDecision::Admitted(super::WorldHeadTransitionPlan {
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
    request: &super::WorldHeadPlanRequest,
    history: &super::choregraph::ChoregraphWorldHistory,
    successor_event: choregraph_history::identity::EventId,
    after: super::WorldHeadState,
    currentness: super::WorldHeadCurrentnessClass,
) -> super::WorldHeadDecision {
    let Some(current) = request.current.as_ref() else {
        return super::WorldHeadDecision::Denied(vec![super::WorldHeadIssue::CurrentHeadRequired]);
    };
    let Some(current_event) = history.events.get(&current.head).copied() else {
        return super::WorldHeadDecision::Denied(vec![super::WorldHeadIssue::ExpectedHistoryHeadMissing]);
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
        return super::WorldHeadDecision::Denied(vec![super::WorldHeadIssue::ChoregraphDenied]);
    };
    if mutation.after.generation != request.claim.successor_generation {
        return super::WorldHeadDecision::Denied(vec![super::WorldHeadIssue::SkippedGeneration]);
    }
    super::WorldHeadDecision::Admitted(super::WorldHeadTransitionPlan {
        claim_ref: request.claim_ref.clone(),
        before: Some(current.clone()),
        after,
        choregraph_before_identity: Some(mutation.before.head.to_string()),
        choregraph_after_identity: mutation.after.head.to_string(),
        currentness,
    })
}
