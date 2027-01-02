pub struct ReconciledOutcome {
    pub decision: molten_core::world_witness::ReconciliationDecision,
    pub outcome: Option<crate::Outcome>,
}

/// Resume only the exact durably staged operation. This never dispatches a new
/// Reserve after a lost response; recovery must first observe the exact pending
/// reservation. External completion cannot grant branch authority.
pub fn reconcile_and_resume<T: crate::provider::Transport, P: crate::provider::Ports>(
    store: &mut crate::store::Database<'_>,
    provider: &mut crate::provider::Index<T, P>,
    request: super::Request<'_>,
    authority: &mut impl crate::FreshAdmission,
) -> molten_node_host::error::Result<ReconciledOutcome> {
    request.stage.validate()?;
    ensure_policy(&request, &mut *authority)?;
    let decision = super::recover(
        store,
        provider,
        super::Request {
            stage: request.stage,
            claim: request.claim,
            template: request.template,
        },
        authority,
    )?;
    let reservation = match &decision {
        molten_core::world_witness::ReconciliationDecision::Finalize(_)
        | molten_core::world_witness::ReconciliationDecision::Retryable
        | molten_core::world_witness::ReconciliationDecision::AlreadyComplete
        | molten_core::world_witness::ReconciliationDecision::Superseded => {
            super::reservation(store, provider, &request)?
        }
        molten_core::world_witness::ReconciliationDecision::Conflict
        | molten_core::world_witness::ReconciliationDecision::Denied(_)
        | molten_core::world_witness::ReconciliationDecision::ManualReview => None,
    };
    let Some(reservation) = reservation else {
        return Ok(ReconciledOutcome {
            decision,
            outcome: None,
        });
    };
    let current = store.current(&request.stage.staged.transition.after.branch_id)?;
    let outcome = match &decision {
        molten_core::world_witness::ReconciliationDecision::Finalize(_) => Some(crate::lifecycle::effects::finalize(
            store,
            provider,
            authority,
            crate::lifecycle::effects::Prepared {
                stage: request.stage,
                claim: request.claim,
                currentness: request.template,
                reservation: &reservation,
            },
        )?),
        molten_core::world_witness::ReconciliationDecision::Retryable
        | molten_core::world_witness::ReconciliationDecision::AlreadyComplete
            if current.as_ref() == Some(&request.stage.staged.transition.after) =>
        {
            Some(crate::lifecycle::effects::complete(store, provider, &reservation, request.template, request.stage)?)
        }
        molten_core::world_witness::ReconciliationDecision::Superseded => {
            Some(if provider.orphan(&reservation).is_err() {
                crate::lifecycle::shell::uncertain(request.stage, crate::UncertaintyPhase::Orphan)
            } else {
                crate::Outcome::Superseded
            })
        }
        molten_core::world_witness::ReconciliationDecision::Retryable
        | molten_core::world_witness::ReconciliationDecision::AlreadyComplete
        | molten_core::world_witness::ReconciliationDecision::Conflict
        | molten_core::world_witness::ReconciliationDecision::Denied(_)
        | molten_core::world_witness::ReconciliationDecision::ManualReview => None,
    };
    debug_assert!(!request.stage.operation_ref.is_empty());
    debug_assert!(reservation.revision > 0);
    Ok(ReconciledOutcome { decision, outcome })
}

fn ensure_policy(
    request: &super::Request<'_>,
    authority: &mut impl crate::FreshAdmission,
) -> molten_node_host::error::Result<()> {
    if authority.witness_policy_ref()? != crate::lifecycle::durable::policy_identity(&request.stage.witness_policy)? {
        return Err(crate::store::failure("installed witness policy changed before reconciliation"));
    }
    Ok(())
}
