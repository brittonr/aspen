/// Inputs of the admission recheck that the store runs inside its mutation boundary.
use super::*;

pub(super) struct FreshRecheckInput<'a> {
    pub(super) plan: &'a molten_core::world_head::TipTransitionPlan,
    pub(super) plan_request: &'a molten_core::world_head::TipPlanRequest,
    pub(super) canonical: &'a super::super::CanonicalTipClaim,
    pub(super) authentication_policy: &'a artifact_auth_core::AuthenticationPolicy,
    pub(super) signatures: &'a [super::super::TipSignatureCarrier],
}

pub(super) fn recheck_fresh<A: WorldHeadAuthorityPort>(
    input: &FreshRecheckInput<'_>,
    authority: &mut A,
    observed: Option<&molten_core::world_head::TipState>,
) -> std::result::Result<super::super::TipFreshAdmission, super::super::TipPortError> {
    if observed != input.plan.before.as_ref() {
        return Err(super::super::TipPortError::new("fresh-head-mismatch", "head changed inside mutation boundary"));
    }
    let fresh_authentication =
        evaluate_tip_authentication(input.canonical, input.authentication_policy, input.signatures, &mut *authority)
            .map_err(|error| super::super::TipPortError::new("fresh-authentication", error.to_string()))?;
    // Re-run pure admission over the fresh signer observations so a signer role, authority,
    // currentness, or threshold withdrawn since planning denies inside the mutation boundary.
    // Branch authority and its generation are rechecked by the store from `fresh_authority`.
    // r[impl molten.world_commit.world_head_truthful_receipts_and_verified_signers]
    let fresh_request = molten_core::world_head::TipPlanRequest {
        current: observed.cloned(),
        authentication: fresh_authentication.observation,
        ..input.plan_request.clone()
    };
    let is_fresh_authentication_admitted = matches!(
        molten_core::world_head::plan_tip_transition(&fresh_request),
        molten_core::world_head::TipDecision::Admitted(fresh_plan) if fresh_plan == *input.plan
    );
    let fresh_authority = authority.observe_authority(
        &input.plan.after.branch_id,
        &input.plan.after.policy_ref,
        input.plan.before.as_ref().map_or(0, |state| state.generation),
    )?;
    debug_assert_eq!(observed, input.plan.before.as_ref());
    debug_assert_eq!(fresh_request.current.as_ref(), observed);
    Ok(super::super::TipFreshAdmission {
        authentication_passed: is_fresh_authentication_admitted,
        authority: fresh_authority,
    })
}

/// Maps the observed CAS outcome to the execution status and issues its receipt records.
pub(super) fn mutation_status(
    mutation: super::super::TipMutationOutcome,
) -> (TipExecutionStatus, Vec<molten_core::world_head::TipError>) {
    match mutation {
        super::super::TipMutationOutcome::Applied => (TipExecutionStatus::Applied, Vec::new()),
        super::super::TipMutationOutcome::AlreadyApplied => (TipExecutionStatus::AlreadyApplied, Vec::new()),
        super::super::TipMutationOutcome::Stale => {
            (TipExecutionStatus::Stale, vec![molten_core::world_head::TipError::StaleExpectedHead])
        }
        super::super::TipMutationOutcome::Uncertain => (TipExecutionStatus::Uncertain, Vec::new()),
    }
}

pub(super) struct OutcomeReceiptContext<'a> {
    pub(super) plan: &'a molten_core::world_head::TipTransitionPlan,
    pub(super) claim: &'a super::super::CanonicalTipClaim,
    pub(super) authentication: &'a TipAuthenticationResult,
    pub(super) authority_ref: &'a str,
}

impl OutcomeReceiptContext<'_> {
    pub(super) fn receipt(
        &self,
        status: TipExecutionStatus,
        issues: &[molten_core::world_head::TipError],
    ) -> molten_node_host::error::Result<super::super::CanonicalTipTransitionReceipt> {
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
    decision: molten_core::world_head::TipDecision,
    canonical: &super::super::CanonicalTipClaim,
    authentication: &TipAuthenticationResult,
    authority_ref: &str,
) -> molten_node_host::error::Result<TipExecutionResult> {
    let issues = decision_issues(decision);
    let receipt = transition_receipt(TransitionReceiptInput {
        decision: DECISION_DENIED,
        plan: None,
        claim: canonical,
        authentication,
        authority_ref,
        issues: &issues,
    })?;
    Ok(TipExecutionResult {
        status: TipExecutionStatus::Denied,
        plan: None,
        issues,
        receipt,
    })
}

pub fn record_tip_conflict<S: WorldHeadConflictPort>(
    store: &mut S,
    plans: &[molten_core::world_head::TipTransitionPlan],
    maximum: u32,
) -> molten_node_host::error::Result<
    Option<(molten_core::world_head::TipConflictSet, super::super::CanonicalTipConflict)>,
> {
    let conflict = molten_core::world_head::classify_tip_divergence(plans, maximum).map_err(|issues| {
        molten_node_host::error::Failure::invalid_harness(format!("world-head conflict denied: {issues:?}"))
    })?;
    let Some(conflict) = conflict else {
        return Ok(None);
    };
    let canonical = super::super::canonical_tip_conflict(&conflict)?;
    store.record_conflict(&conflict, &canonical).map_err(port_error)?;
    Ok(Some((conflict, canonical)))
}
