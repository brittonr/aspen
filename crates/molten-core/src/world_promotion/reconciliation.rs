use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

// r[impl molten.world_promotion.reconciliation]
pub fn classify_rollout_commit(
    plan: &RolloutBlueprint,
    observation: &RolloutCommitObservation,
) -> Result<RolloutPersistence, Vec<RolloutIssue>> {
    let shared_observation = match observation {
        RolloutCommitObservation::Applied => {
            transactional_reconciliation_core::CommitObservation::Applied(plan.transaction.persistence_binding)
        }
        RolloutCommitObservation::NotApplied {
            current_head,
            current_generation,
        } => transactional_reconciliation_core::CommitObservation::NotApplied {
            current_revision: transactional_reconciliation_core::Revision::observed(*current_generation),
            current_content_identity: super::planning::transaction::identity(current_head.as_str())?,
        },
        RolloutCommitObservation::OutcomeUnknown => {
            transactional_reconciliation_core::CommitObservation::OutcomeUnknown
        }
        RolloutCommitObservation::RepairReported => {
            transactional_reconciliation_core::CommitObservation::RepairReported
        }
        RolloutCommitObservation::Corrupt => transactional_reconciliation_core::CommitObservation::Corrupt,
        RolloutCommitObservation::Inconsistent => transactional_reconciliation_core::CommitObservation::Inconsistent,
    };
    let classified = persistence(
        plan,
        transactional_reconciliation_core::classify_commit(plan.transaction.persistence_binding, shared_observation),
    );
    debug_assert!(!classified.mutation_authorized_by_evidence);
    debug_assert!(!classified.dispatch_eligible || matches!(observation, RolloutCommitObservation::Applied));
    Ok(classified)
}

// r[impl molten.world_promotion.reconciliation]
pub fn reconcile_rollout_read_back(
    plan: &RolloutBlueprint,
    prior: &RolloutPersistence,
    observation: &RolloutReadBackObservation,
) -> Result<RolloutPersistence, Vec<RolloutIssue>> {
    let shared_observation = match observation {
        RolloutReadBackObservation::Prior { head, generation } => {
            transactional_reconciliation_core::ReadBackObservation::Prior {
                revision: transactional_reconciliation_core::Revision::observed(*generation),
                content_identity: super::planning::transaction::identity(head.as_str())?,
            }
        }
        RolloutReadBackObservation::Reservation => {
            transactional_reconciliation_core::ReadBackObservation::Reservation(plan.transaction.persistence_binding)
        }
        RolloutReadBackObservation::Missing => transactional_reconciliation_core::ReadBackObservation::Missing,
        RolloutReadBackObservation::Corrupt => transactional_reconciliation_core::ReadBackObservation::Corrupt,
    };
    let reconciled =
        transactional_reconciliation_core::reconcile_read_back(prior.shared, shared_observation).map_err(tx_error)?;
    Ok(persistence(plan, reconciled))
}

fn persistence(
    plan: &RolloutBlueprint,
    shared: transactional_reconciliation_core::PersistenceDecision,
) -> RolloutPersistence {
    let is_dispatch_eligible = shared.state() == transactional_reconciliation_core::PersistenceState::Published
        && transactional_reconciliation_core::admit_published(shared, plan.transaction.publication_reservation).is_ok();
    RolloutPersistence {
        shared,
        dispatch_eligible: is_dispatch_eligible,
        mutation_authorized_by_evidence: false,
        non_claims: rollout_non_claims(),
    }
}

fn tx_error(error: transactional_reconciliation_core::CoreError) -> Vec<RolloutIssue> {
    vec![RolloutIssue::TransactionalMapping(format!("{error:?}"))]
}
