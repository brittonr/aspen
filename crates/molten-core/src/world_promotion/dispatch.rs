use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

// r[impl molten.world_promotion.dispatch]
pub fn plan_rollout_send(
    plan: &RolloutBlueprint,
    reservation: &RolloutReleaseReservation,
    facts: &RolloutSendFacts,
    attempt_ref: &WorldReleaseAttemptRef,
) -> Result<RolloutSendPlan, Vec<RolloutIssue>> {
    validate_send(plan, reservation, facts)?;
    let expected_attempt = super::planning::expected_attempt_ref(reservation)?;
    if &expected_attempt != attempt_ref {
        return Err(vec![RolloutIssue::AttemptIdentityReused]);
    }
    let shared = shared_release_operation(plan, &reservation.reservation_ref)?;
    let current = super::planning::transaction::tx_current_facts(plan)?;
    transactional_reconciliation_core::admit_dispatch(
        &plan.transaction.shared_plan,
        &current,
        shared.initial_attempt,
        transactional_reconciliation_core::ReservationObservation::Durable(shared.initial_attempt),
    )
    .map_err(tx_error)?;
    debug_assert_eq!(&expected_attempt, attempt_ref);
    debug_assert_eq!(facts.observed_generation, reservation.generation);
    Ok(RolloutSendPlan {
        reservation_ref: reservation.reservation_ref.clone(),
        attempt_ref: attempt_ref.clone(),
        operation_ref: reservation.operation_ref.clone(),
        intent_ref: reservation.intent_ref.clone(),
        idempotency_ref: reservation.reservation_ref.clone(),
        dispatch_authorized: true,
        non_claims: rollout_non_claims(),
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum DuplicateRiskAck {
    Missing,
    Accepted,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum UnknownOutcomeAck {
    Missing,
    Accepted,
}

// r[impl molten.world_promotion.dispatch]
pub fn plan_rollout_retry(
    plan: &RolloutBlueprint,
    reservation: &RolloutReleaseReservation,
    previous: &RolloutAttemptRecord,
    next_attempt_ref: WorldReleaseAttemptRef,
    duplicate_risk: DuplicateRiskAck,
) -> Result<RolloutRetryPlan, Vec<RolloutIssue>> {
    if previous.reservation_ref != reservation.reservation_ref || previous.state != RolloutReleaseState::Uncertain {
        return Err(vec![RolloutIssue::ReservationNotCommitted]);
    }
    if previous.attempt_ref == next_attempt_ref {
        return Err(vec![RolloutIssue::AttemptIdentityReused]);
    }
    if duplicate_risk != DuplicateRiskAck::Accepted {
        return Err(vec![RolloutIssue::RetryAcknowledgementRequired]);
    }
    let shared = shared_release_operation(plan, &reservation.reservation_ref)?;
    let current = super::planning::transaction::tx_current_facts(plan)?;
    let next_shared = transactional_reconciliation_core::plan_retry(
        &plan.transaction.shared_plan,
        &current,
        transactional_reconciliation_core::AttemptState::PendingUnobserved(shared.initial_attempt),
        super::planning::transaction::identity(next_attempt_ref.as_str())?,
        transactional_reconciliation_core::DuplicateRiskAcknowledgement::Accepted,
    )
    .map_err(tx_error)?;
    debug_assert_ne!(previous.attempt_ref, next_attempt_ref);
    debug_assert_eq!(duplicate_risk, DuplicateRiskAck::Accepted);
    Ok(RolloutRetryPlan {
        reservation_ref: reservation.reservation_ref.clone(),
        previous_attempt_ref: previous.attempt_ref.clone(),
        next_attempt_ref,
        shared_attempt: next_shared,
        duplicate_risk_acknowledged: true,
        same_logical_release: true,
        external_completion_proven: false,
        non_claims: rollout_non_claims(),
    })
}

pub fn classify_attempt_observation(
    dispatch: &RolloutSendPlan,
    observation: RolloutAttemptObservation,
) -> RolloutAttemptRecord {
    let (state, observation_ref, outcome) = match observation {
        RolloutAttemptObservation::Succeeded(reference) => {
            (RolloutReleaseState::Observed, Some(reference), RolloutAttemptOutcome::Succeeded)
        }
        RolloutAttemptObservation::Failed(reference) => {
            (RolloutReleaseState::Observed, Some(reference), RolloutAttemptOutcome::Failed)
        }
        RolloutAttemptObservation::Unknown => (RolloutReleaseState::Uncertain, None, RolloutAttemptOutcome::Unknown),
        RolloutAttemptObservation::Duplicate(reference) => {
            (RolloutReleaseState::Uncertain, Some(reference), RolloutAttemptOutcome::Unknown)
        }
        RolloutAttemptObservation::Conflict(reference) => {
            (RolloutReleaseState::Conflict, Some(reference), RolloutAttemptOutcome::Unknown)
        }
    };
    debug_assert!(state != RolloutReleaseState::Observed || observation_ref.is_some());
    debug_assert!(outcome == RolloutAttemptOutcome::Unknown || state == RolloutReleaseState::Observed);
    RolloutAttemptRecord {
        reservation_ref: dispatch.reservation_ref.clone(),
        attempt_ref: dispatch.attempt_ref.clone(),
        state,
        observation_ref,
        outcome,
        external_completion_proven: false,
    }
}

pub fn acknowledge_attempt(record: &RolloutAttemptRecord) -> Result<RolloutAttemptRecord, RolloutIssue> {
    if record.state != RolloutReleaseState::Observed
        || record.observation_ref.is_none()
        || record.outcome != RolloutAttemptOutcome::Succeeded
    {
        return Err(RolloutIssue::ReservationNotCommitted);
    }
    let mut acknowledged = record.clone();
    acknowledged.state = RolloutReleaseState::Acknowledged;
    acknowledged.external_completion_proven = true;
    Ok(acknowledged)
}

/// Abandons one uncertain attempt and its uncertain reservation together, so the reservation
/// leaves `Uncertain` in the same transition as its attempt.
// r[impl molten.world_commit.promotion_atomic_dispatch_and_readback]
pub fn abandon_uncertain_attempt(
    plan: &RolloutBlueprint,
    reservation: &RolloutReleaseReservation,
    record: &RolloutAttemptRecord,
    unknown_outcome: UnknownOutcomeAck,
) -> Result<RolloutAbandonment, Vec<RolloutIssue>> {
    if record.state != RolloutReleaseState::Uncertain
        || record.reservation_ref != reservation.reservation_ref
        || reservation.state != RolloutReleaseState::Uncertain
    {
        return Err(vec![RolloutIssue::ReservationNotCommitted]);
    }
    let shared = shared_release_operation(plan, &reservation.reservation_ref)?;
    transactional_reconciliation_core::abandon_attempt(
        transactional_reconciliation_core::AttemptState::PendingUnobserved(shared.initial_attempt),
        match unknown_outcome {
            UnknownOutcomeAck::Accepted => transactional_reconciliation_core::UnknownOutcomeAcknowledgement::Accepted,
            UnknownOutcomeAck::Missing => transactional_reconciliation_core::UnknownOutcomeAcknowledgement::Missing,
        },
    )
    .map_err(tx_error)?;
    let mut attempt = record.clone();
    attempt.state = RolloutReleaseState::Abandoned;
    attempt.external_completion_proven = false;
    let mut abandoned_reservation = reservation.clone();
    abandoned_reservation.state = RolloutReleaseState::Abandoned;
    debug_assert_eq!(attempt.state, RolloutReleaseState::Abandoned);
    debug_assert_eq!(abandoned_reservation.state, RolloutReleaseState::Abandoned);
    Ok(RolloutAbandonment {
        attempt,
        reservation: abandoned_reservation,
    })
}

/// The attempt identity a reservation's first dispatch must use.
pub fn initial_attempt_ref(
    reservation: &RolloutReleaseReservation,
) -> Result<WorldReleaseAttemptRef, Vec<RolloutIssue>> {
    super::planning::expected_attempt_ref(reservation)
}

pub fn blocked_reservation(reservation: &RolloutReleaseReservation) -> RolloutReleaseReservation {
    let mut blocked = reservation.clone();
    blocked.state = RolloutReleaseState::Blocked;
    blocked
}

pub fn denied_reservation(reservation: &RolloutReleaseReservation) -> RolloutReleaseReservation {
    let mut denied = reservation.clone();
    denied.state = RolloutReleaseState::Denied;
    denied
}

fn validate_send(
    plan: &RolloutBlueprint,
    reservation: &RolloutReleaseReservation,
    facts: &RolloutSendFacts,
) -> Result<(), Vec<RolloutIssue>> {
    let mut issues = Vec::with_capacity(MAX_WORLD_PROMOTION_DIAGNOSTICS);
    let is_known = plan.reservations.iter().any(|expected| {
        expected.reservation_ref == reservation.reservation_ref && expected.intent_ref == reservation.intent_ref
    });
    if !is_known || !matches!(reservation.state, RolloutReleaseState::Committed | RolloutReleaseState::Claimed) {
        issues.push(RolloutIssue::ReservationNotCommitted);
    }
    if facts.observed_generation != reservation.generation {
        issues.push(RolloutIssue::DispatchGenerationMismatch);
    }
    if !facts.authority_admitted {
        issues.push(RolloutIssue::DispatchAuthorityDenied);
    }
    if !facts.policy_admitted {
        issues.push(RolloutIssue::DispatchPolicyDenied);
    }
    if !facts.capability_admitted {
        issues.push(RolloutIssue::DispatchCapabilityDenied);
    }
    if !facts.handler_matches {
        issues.push(RolloutIssue::DispatchHandlerMismatch);
    }
    if !facts.adapter_matches {
        issues.push(RolloutIssue::DispatchAdapterMismatch);
    }
    if issues.is_empty() {
        debug_assert!(is_known);
        debug_assert_eq!(facts.observed_generation, reservation.generation);
        Ok(())
    } else {
        issues.sort();
        issues.dedup();
        Err(issues)
    }
}

fn shared_release_operation<'a>(
    plan: &'a RolloutBlueprint,
    reservation_ref: &WorldReleaseReservationRef,
) -> Result<&'a TransactionalReleaseOperation, Vec<RolloutIssue>> {
    plan.transaction
        .release_operations
        .iter()
        .find(|operation| &operation.reservation_ref == reservation_ref)
        .ok_or_else(|| {
            vec![RolloutIssue::TransactionalMapping(
                "release-operation-missing".to_string(),
            )]
        })
}

fn tx_error(error: transactional_reconciliation_core::CoreError) -> Vec<RolloutIssue> {
    vec![RolloutIssue::TransactionalMapping(format!("{error:?}"))]
}
