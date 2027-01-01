/// Inputs of the admission recheck that the store runs inside its mutation boundary.
use super::*;

pub(super) struct FreshAdmissionInput<'a> {
    pub(super) plan: &'a molten_core::world_head::WorldHeadTransitionPlan,
    pub(super) plan_request: &'a molten_core::world_head::WorldHeadPlanRequest,
    pub(super) canonical: &'a super::super::CanonicalWorldHeadClaim,
    pub(super) authentication_policy: &'a artifact_auth_core::AuthenticationPolicy,
    pub(super) signatures: &'a [super::super::WorldHeadSignatureCarrier],
}

pub(super) fn fresh_admission<A: WorldHeadAuthorityPort>(
    input: &FreshAdmissionInput<'_>,
    authority: &mut A,
    observed: Option<&molten_core::world_head::WorldHeadState>,
) -> std::result::Result<super::super::WorldHeadFreshAdmission, super::super::WorldHeadPortError> {
    if observed != input.plan.before.as_ref() {
        return Err(super::super::WorldHeadPortError::new(
            "fresh-head-mismatch",
            "head changed inside mutation boundary",
        ));
    }
    let fresh_authentication = evaluate_world_head_authentication(
        input.canonical,
        input.authentication_policy,
        input.signatures,
        &mut *authority,
    )
    .map_err(|error| super::super::WorldHeadPortError::new("fresh-authentication", error.to_string()))?;
    // Re-run pure admission over the fresh signer observations so a signer role, authority,
    // currentness, or threshold withdrawn since planning denies inside the mutation boundary.
    // Branch authority and its generation are rechecked by the store from `fresh_authority`.
    // r[impl molten.world_commit.world_head_truthful_receipts_and_verified_signers]
    let fresh_request = molten_core::world_head::WorldHeadPlanRequest {
        current: observed.cloned(),
        authentication: fresh_authentication.observation,
        ..input.plan_request.clone()
    };
    let is_fresh_authentication_admitted = matches!(
        molten_core::world_head::plan_world_head_transition(&fresh_request),
        molten_core::world_head::WorldHeadDecision::Admitted(fresh_plan) if fresh_plan == *input.plan
    );
    let fresh_authority = authority.observe_authority(
        &input.plan.after.branch_id,
        &input.plan.after.policy_ref,
        input.plan.before.as_ref().map_or(0, |state| state.generation),
    )?;
    Ok(super::super::WorldHeadFreshAdmission {
        authentication_passed: is_fresh_authentication_admitted,
        authority: fresh_authority,
    })
}

/// Maps the observed CAS outcome to the execution status and issues its receipt records.
pub(super) fn mutation_status(
    mutation: super::super::WorldHeadMutationOutcome,
) -> (WorldHeadExecutionStatus, Vec<molten_core::world_head::WorldHeadIssue>) {
    match mutation {
        super::super::WorldHeadMutationOutcome::Applied => (WorldHeadExecutionStatus::Applied, Vec::new()),
        super::super::WorldHeadMutationOutcome::AlreadyApplied => {
            (WorldHeadExecutionStatus::AlreadyApplied, Vec::new())
        }
        super::super::WorldHeadMutationOutcome::Stale => {
            (WorldHeadExecutionStatus::Stale, vec![molten_core::world_head::WorldHeadIssue::StaleExpectedHead])
        }
        super::super::WorldHeadMutationOutcome::Uncertain => (WorldHeadExecutionStatus::Uncertain, Vec::new()),
    }
}

pub(super) struct OutcomeReceiptContext<'a> {
    pub(super) plan: &'a molten_core::world_head::WorldHeadTransitionPlan,
    pub(super) claim: &'a super::super::CanonicalWorldHeadClaim,
    pub(super) authentication: &'a WorldHeadAuthenticationResult,
    pub(super) authority_ref: &'a str,
}

impl OutcomeReceiptContext<'_> {
    pub(super) fn receipt(
        &self,
        status: WorldHeadExecutionStatus,
        issues: &[molten_core::world_head::WorldHeadIssue],
    ) -> molten_node_host::error::Result<super::super::CanonicalWorldHeadTransitionReceipt> {
        transition_receipt(TransitionReceiptInput {
            decision: status.as_str(),
            plan: Some(self.plan),
            claim: self.claim,
            authentication: self.authentication,
            authority_ref: self.authority_ref,
            issues,
        })
    }
}

pub(super) fn denied_execution(
    decision: molten_core::world_head::WorldHeadDecision,
    canonical: &super::super::CanonicalWorldHeadClaim,
    authentication: &WorldHeadAuthenticationResult,
    authority_ref: &str,
) -> molten_node_host::error::Result<WorldHeadExecutionResult> {
    let issues = decision_issues(decision);
    let receipt = transition_receipt(TransitionReceiptInput {
        decision: DECISION_DENIED,
        plan: None,
        claim: canonical,
        authentication,
        authority_ref,
        issues: &issues,
    })?;
    Ok(WorldHeadExecutionResult {
        status: WorldHeadExecutionStatus::Denied,
        plan: None,
        issues,
        receipt,
    })
}

pub fn record_world_head_conflict<S: WorldHeadConflictPort>(
    store: &mut S,
    plans: &[molten_core::world_head::WorldHeadTransitionPlan],
    maximum: u32,
) -> molten_node_host::error::Result<
    Option<(molten_core::world_head::WorldHeadConflictSet, super::super::CanonicalWorldHeadConflict)>,
> {
    let conflict = molten_core::world_head::classify_world_head_conflict(plans, maximum).map_err(|issues| {
        molten_node_host::error::Failure::invalid_harness(format!("world-head conflict denied: {issues:?}"))
    })?;
    let Some(conflict) = conflict else {
        return Ok(None);
    };
    let canonical = super::super::canonical_world_head_conflict(&conflict)?;
    store.record_conflict(&conflict, &canonical).map_err(port_error)?;
    Ok(Some((conflict, canonical)))
}
