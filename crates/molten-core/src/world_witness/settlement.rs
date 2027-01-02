#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReconciliationInput {
    pub finalization: super::planning::FinalizationInput,
    pub publication_intent: transactional_reconciliation_core::PublicationIntent,
    pub publication_observation: transactional_reconciliation_core::PublicationObservation,
    pub reservation: transactional_reconciliation_core::AttemptReservation,
    pub operation: transactional_reconciliation_core::Operation,
    pub terminal: Option<transactional_reconciliation_core::TerminalObservation>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReconciliationDecision {
    Finalize(Box<super::planning::FinalizationPlan>),
    AlreadyComplete,
    Superseded,
    Conflict,
    Retryable,
    Denied(super::domain::WitnessIssue),
    ManualReview,
}

/// Uncertainty is not permission to dispatch a new append or local mutation.
// r[impl molten.world_witness.reconciliation]
pub fn reconcile(input: &ReconciliationInput) -> ReconciliationDecision {
    if let Err(issue) = super::bounds::validate_stage(&input.finalization.staged)
        .and_then(|()| input.finalization.durable_stage.as_ref().map_or(Ok(()), super::bounds::validate_stage))
        .and_then(|()| super::bounds::validate(&input.finalization.currentness))
    {
        return ReconciliationDecision::Denied(issue);
    }
    let staged = &input.finalization.staged;
    if binding_is_invalid(input) {
        return ReconciliationDecision::ManualReview;
    }
    debug_assert_eq!(input.finalization.currentness.operation_id, staged.operation_id);
    debug_assert_eq!(input.operation.idempotency_identity(), input.reservation.operation_identity());
    let publication = transactional_reconciliation_core::classify_publication(
        &input.publication_intent,
        input.publication_observation,
    );
    let recovery = transactional_reconciliation_core::recover_attempt(input.reservation, input.terminal);
    match publication {
        transactional_reconciliation_core::PublicationClassification::Invalid => ReconciliationDecision::Conflict,
        transactional_reconciliation_core::PublicationClassification::Uncertain => ReconciliationDecision::ManualReview,
        transactional_reconciliation_core::PublicationClassification::Stale => ReconciliationDecision::Superseded,
        transactional_reconciliation_core::PublicationClassification::Published => {
            if input.finalization.current_head.as_ref() != Some(&staged.transition.after) {
                return ReconciliationDecision::Conflict;
            }
            match super::validation::validate_committed_currentness(&input.finalization.currentness) {
                Ok(_) => ReconciliationDecision::AlreadyComplete,
                Err(issue) => ReconciliationDecision::Denied(issue),
            }
        }
        transactional_reconciliation_core::PublicationClassification::NotPublished => match recovery {
            transactional_reconciliation_core::RecoveryDecision::PendingUnobserved => {
                ReconciliationDecision::ManualReview
            }
            transactional_reconciliation_core::RecoveryDecision::Terminal(
                transactional_reconciliation_core::EffectTerminal::Failed(_),
            ) => ReconciliationDecision::Retryable,
            transactional_reconciliation_core::RecoveryDecision::Terminal(
                transactional_reconciliation_core::EffectTerminal::Succeeded(_),
            ) => match super::planning::plan_finalization(&input.finalization) {
                Ok(plan) => ReconciliationDecision::Finalize(Box::new(plan)),
                Err(super::domain::WitnessIssue::LocalConflict) => ReconciliationDecision::Superseded,
                Err(issue) => ReconciliationDecision::Denied(issue),
            },
        },
    }
}

fn binding_is_invalid(input: &ReconciliationInput) -> bool {
    operation_identity_bytes(&input.finalization.staged.operation_id).as_ref()
        != Some(input.operation.input().as_bytes())
        || operation_identity_bytes(input.finalization.staged.transition.claim_ref.as_str()).as_ref()
            != Some(input.operation.subject().as_bytes())
        || input.operation.idempotency_identity() != input.reservation.operation_identity()
        || input.operation.generation()
            != transactional_reconciliation_core::Generation::observed(
                input.finalization.staged.transition.after.generation,
            )
        || input.reservation.plan_identity() != input.publication_intent.plan_identity()
        || input.publication_intent.expected_revision()
            != transactional_reconciliation_core::Revision::observed(
                input.finalization.staged.transition.before.as_ref().map_or(0, |state| state.generation),
            )
        || input.publication_intent.successor_revision()
            != transactional_reconciliation_core::Revision::observed(
                input.finalization.staged.transition.after.generation,
            )
        || operation_identity_bytes(input.finalization.staged.transition.after.head.as_str()).as_ref()
            != Some(input.publication_intent.successor_content_identity().as_bytes())
        || input.finalization.currentness.subject != super::planning::subject(&input.finalization.staged)
        || input.finalization.currentness.operation_id != input.finalization.staged.operation_id
        || input.finalization.currentness.selected_profile != input.finalization.staged.selected_profile
        || input.finalization.currentness.retained != input.finalization.staged.retained
}

fn operation_identity_bytes(value: &str) -> Option<[u8; 32]> {
    let hex = value.strip_prefix("blake3:")?;
    if hex.len() != 64 || !hex.bytes().all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase()) {
        return None;
    }
    let mut bytes = [0; 32];
    for (index, pair) in hex.as_bytes().chunks_exact(2).enumerate() {
        let upper = char::from(pair[0]).to_digit(16)?;
        let lower = char::from(pair[1]).to_digit(16)?;
        bytes[index] = u8::try_from(upper.saturating_mul(16).saturating_add(lower)).ok()?;
    }
    if bytes.iter().all(|byte| *byte == 0) {
        return None;
    }
    Some(bytes)
}
