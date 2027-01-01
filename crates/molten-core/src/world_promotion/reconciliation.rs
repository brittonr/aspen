use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

// r[impl molten.world_promotion.reconciliation]
pub fn classify_promotion_commit(
    plan: &WorldPromotionPlan,
    observation: &WorldPromotionCommitObservation,
) -> Result<WorldPromotionPersistence, Vec<WorldPromotionIssue>> {
    let shared_observation = match observation {
        WorldPromotionCommitObservation::Applied => {
            transactional_reconciliation_core::CommitObservation::Applied(plan.transaction.persistence_binding)
        }
        WorldPromotionCommitObservation::NotApplied {
            current_head,
            current_generation,
        } => transactional_reconciliation_core::CommitObservation::NotApplied {
            current_revision: transactional_reconciliation_core::Revision::observed(*current_generation),
            current_content_identity: super::planning::transaction::identity(current_head.as_str())?,
        },
        WorldPromotionCommitObservation::OutcomeUnknown => {
            transactional_reconciliation_core::CommitObservation::OutcomeUnknown
        }
        WorldPromotionCommitObservation::RepairReported => {
            transactional_reconciliation_core::CommitObservation::RepairReported
        }
        WorldPromotionCommitObservation::Corrupt => transactional_reconciliation_core::CommitObservation::Corrupt,
        WorldPromotionCommitObservation::Inconsistent => {
            transactional_reconciliation_core::CommitObservation::Inconsistent
        }
    };
    Ok(persistence(
        plan,
        transactional_reconciliation_core::classify_commit(plan.transaction.persistence_binding, shared_observation),
    ))
}

// r[impl molten.world_promotion.reconciliation]
pub fn reconcile_promotion_read_back(
    plan: &WorldPromotionPlan,
    prior: &WorldPromotionPersistence,
    observation: &WorldPromotionReadBackObservation,
) -> Result<WorldPromotionPersistence, Vec<WorldPromotionIssue>> {
    let shared_observation = match observation {
        WorldPromotionReadBackObservation::Prior { head, generation } => {
            transactional_reconciliation_core::ReadBackObservation::Prior {
                revision: transactional_reconciliation_core::Revision::observed(*generation),
                content_identity: super::planning::transaction::identity(head.as_str())?,
            }
        }
        WorldPromotionReadBackObservation::Reservation => {
            transactional_reconciliation_core::ReadBackObservation::Reservation(plan.transaction.persistence_binding)
        }
        WorldPromotionReadBackObservation::Missing => transactional_reconciliation_core::ReadBackObservation::Missing,
        WorldPromotionReadBackObservation::Corrupt => transactional_reconciliation_core::ReadBackObservation::Corrupt,
    };
    let reconciled = transactional_reconciliation_core::reconcile_read_back(prior.shared, shared_observation)
        .map_err(transaction_error)?;
    Ok(persistence(plan, reconciled))
}

fn persistence(
    plan: &WorldPromotionPlan,
    shared: transactional_reconciliation_core::PersistenceDecision,
) -> WorldPromotionPersistence {
    let is_dispatch_eligible = shared.state() == transactional_reconciliation_core::PersistenceState::Published
        && transactional_reconciliation_core::admit_published(shared, plan.transaction.publication_reservation).is_ok();
    WorldPromotionPersistence {
        shared,
        dispatch_eligible: is_dispatch_eligible,
        mutation_authorized_by_evidence: false,
        non_claims: promotion_non_claims(),
    }
}

fn transaction_error(error: transactional_reconciliation_core::CoreError) -> Vec<WorldPromotionIssue> {
    vec![WorldPromotionIssue::TransactionalMapping(format!("{error:?}"))]
}
