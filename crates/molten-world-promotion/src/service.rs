use molten_core::world_promotion::*;

use super::*;

pub struct RolloutPorts<'a, C, T, R> {
    pub current: &'a mut C,
    pub transaction: &'a mut T,
    pub receipts: &'a mut R,
}

#[derive(Debug, Clone)]
pub struct RolloutOutcome {
    pub plan: RolloutBlueprint,
    pub committed_reservations: Vec<RolloutReleaseReservation>,
    pub persistence: RolloutPersistence,
    pub canonical_plan: CanonicalRolloutRecord,
    pub canonical_reservations: Vec<CanonicalRolloutRecord>,
    pub canonical_receipt: CanonicalRolloutRecord,
    pub replayed: bool,
}

// r[impl molten.world_promotion.transaction]
// r[impl molten.world_promotion.reconciliation]
pub fn execute_rollout<C, T, R>(
    request: &RolloutRequest,
    ports: RolloutPorts<'_, C, T, R>,
) -> molten_node_host::error::Result<RolloutOutcome>
where
    C: WorldPromotionCurrentPort,
    T: WorldPromotionTransactionPort,
    R: WorldPromotionReceiptPort,
{
    let plan = plan_rollout(request).map_err(|issues| {
        molten_node_host::error::Failure::invalid_harness(format!("world promotion planning denied: {issues:?}"))
    })?;
    let canonical_plan = canonical_rollout_plan(&plan)?;
    let committed_reservations = plan
        .reservations
        .iter()
        .cloned()
        .map(|mut reservation| {
            reservation.state = RolloutReleaseState::Committed;
            reservation
        })
        .collect::<Vec<_>>();
    let canonical_reservations = committed_reservations
        .iter()
        .map(canonical_reservation)
        .collect::<molten_node_host::error::Result<Vec<_>>>()?;
    let stored_identity = ports.transaction.read_promotion_identity(&plan.operation_ref)?;
    let decision = match &stored_identity {
        None => RolloutRetryDecision::New,
        Some(StoredRolloutIdentity::Current(existing)) => evaluate_rollout_retry(&plan.identity, Some(existing)),
        Some(StoredRolloutIdentity::Legacy { .. }) => RolloutRetryDecision::Replay,
    };
    if decision == RolloutRetryDecision::IncompatibleRequest {
        return Err(molten_node_host::error::Failure::invalid_harness(format!(
            "promotion identity conflict for operation {}",
            plan.operation_ref
        )));
    }
    let (persistence, replayed) = if decision == RolloutRetryDecision::Replay {
        let observation = replay_observation(&plan, &stored_identity, ports.transaction)?;
        let persistence = classify_rollout_commit(&plan, &observation).map_err(|issues| {
            molten_node_host::error::Failure::invalid_harness(format!(
                "promotion replay classification failed: {issues:?}"
            ))
        })?;
        (persistence, true)
    } else {
        let persistence =
            commit_persistence(&plan, &canonical_plan, &canonical_reservations, ports.current, ports.transaction)?;
        (persistence, false)
    };
    let canonical_receipt = canonical_persisted_state(&plan, &persistence)?;
    ports.receipts.publish_promotion_receipt(&canonical_receipt)?;
    debug_assert_eq!(committed_reservations.len(), plan.reservations.len());
    debug_assert_eq!(canonical_reservations.len(), committed_reservations.len());
    Ok(RolloutOutcome {
        plan,
        committed_reservations,
        persistence,
        canonical_plan,
        canonical_reservations,
        canonical_receipt,
        replayed,
    })
}

fn replay_observation<T: WorldPromotionTransactionPort>(
    plan: &RolloutBlueprint,
    stored_identity: &Option<StoredRolloutIdentity>,
    transaction: &T,
) -> molten_node_host::error::Result<RolloutCommitObservation> {
    if matches!(stored_identity, Some(StoredRolloutIdentity::Legacy { .. })) {
        return Ok(RolloutCommitObservation::OutcomeUnknown);
    }
    Ok(match transaction.read_back_promotion(plan)? {
        RolloutReadBackObservation::Reservation => RolloutCommitObservation::Applied,
        RolloutReadBackObservation::Prior { head, generation } => RolloutCommitObservation::NotApplied {
            current_head: head,
            current_generation: generation,
        },
        RolloutReadBackObservation::Missing | RolloutReadBackObservation::Corrupt => {
            RolloutCommitObservation::OutcomeUnknown
        }
    })
}

fn commit_persistence<C, T>(
    plan: &RolloutBlueprint,
    canonical_plan: &CanonicalRolloutRecord,
    canonical_reservations: &[CanonicalRolloutRecord],
    current: &mut C,
    transaction: &mut T,
) -> molten_node_host::error::Result<RolloutPersistence>
where
    C: WorldPromotionCurrentPort,
    T: WorldPromotionTransactionPort,
{
    let facts = current.observe_transaction(plan)?;
    let observation = transaction.commit_promotion(plan, canonical_plan, canonical_reservations, &facts)?;
    let mut persistence = classify_rollout_commit(plan, &observation).map_err(|issues| {
        molten_node_host::error::Failure::invalid_harness(format!("promotion commit classification failed: {issues:?}"))
    })?;
    if persistence.shared.quarantine() != transactional_reconciliation_core::QuarantineStatus::Clear {
        let read_back = transaction.read_back_promotion(plan)?;
        persistence = reconcile_rollout_read_back(plan, &persistence, &read_back).map_err(|issues| {
            molten_node_host::error::Failure::invalid_harness(format!("promotion readback failed: {issues:?}"))
        })?;
    }
    Ok(persistence)
}

pub struct DispatchPorts<'a, T, A, D, R> {
    pub transaction: &'a mut T,
    pub admission: &'a mut A,
    pub dispatcher: &'a mut D,
    pub receipts: &'a mut R,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DispatchDecision {
    Dispatched,
    Blocked,
}

#[derive(Debug, Clone)]
pub struct DispatchOutcome {
    pub decision: DispatchDecision,
    pub reservation: RolloutReleaseReservation,
    pub attempt: Option<RolloutAttemptRecord>,
    pub issue_codes: Vec<String>,
    pub canonical_receipt: CanonicalRolloutRecord,
}

// r[impl molten.world_promotion.dispatch]
// r[impl molten.world_commit.promotion_atomic_dispatch_and_readback]
pub fn dispatch_reservation<T, A, D, R>(
    plan: &RolloutBlueprint,
    reservation_ref: &WorldReleaseReservationRef,
    attempt_ref: &WorldReleaseAttemptRef,
    ports: DispatchPorts<'_, T, A, D, R>,
) -> molten_node_host::error::Result<DispatchOutcome>
where
    T: WorldPromotionTransactionPort,
    A: WorldEffectAdmissionPort,
    D: WorldEffectDispatcherPort,
    R: WorldPromotionReceiptPort,
{
    let reservation = ports
        .transaction
        .claim_reservation(reservation_ref)?
        .ok_or_else(|| molten_node_host::error::Failure::invalid_harness("world reservation does not exist"))?;
    let facts = ports.admission.observe_dispatch(plan, &reservation)?;
    let dispatch = match plan_rollout_send(plan, &reservation, &facts, attempt_ref) {
        Ok(dispatch) => dispatch,
        Err(issues) => return block_dispatch(reservation, issues, ports.transaction, ports.receipts),
    };
    let mut attempting_reservation = reservation;
    attempting_reservation.state = RolloutReleaseState::Attempting;
    let attempting = RolloutAttemptRecord {
        reservation_ref: attempting_reservation.reservation_ref.clone(),
        attempt_ref: dispatch.attempt_ref.clone(),
        state: RolloutReleaseState::Attempting,
        observation_ref: None,
        outcome: RolloutAttemptOutcome::Unknown,
        external_completion_proven: false,
    };
    // The reservation and its attempt become `attempting` together, before the effect.
    ports.transaction.record_attempt_transition(&attempting_reservation, &attempting)?;
    let observation = match ports.dispatcher.dispatch(&dispatch) {
        Ok(observation) => observation,
        Err(error) => {
            return Err(
                match super::recovery::record_uncertain_attempt(
                    &attempting_reservation,
                    &dispatch.attempt_ref,
                    ports.transaction,
                    ports.receipts,
                ) {
                    Ok(_) => error,
                    Err(recording_error) => molten_node_host::error::Failure::invalid_harness(format!(
                        "world dispatch failed: {error}; recording its uncertain outcome also failed: {recording_error}"
                    )),
                },
            );
        }
    };
    let attempt = classify_attempt_observation(&dispatch, observation);
    let mut terminal_reservation = attempting_reservation;
    terminal_reservation.state = attempt.state;
    ports.transaction.record_attempt_transition(&terminal_reservation, &attempt)?;
    let canonical_receipt = canonical_observation(&attempt)?;
    ports.receipts.publish_promotion_receipt(&canonical_receipt)?;
    debug_assert_eq!(terminal_reservation.state, attempt.state);
    debug_assert!(!canonical_receipt.bytes.is_empty());
    Ok(DispatchOutcome {
        decision: DispatchDecision::Dispatched,
        reservation: terminal_reservation,
        attempt: Some(attempt),
        issue_codes: Vec::new(),
        canonical_receipt,
    })
}

fn block_dispatch<T, R>(
    reservation: RolloutReleaseReservation,
    issues: Vec<RolloutIssue>,
    transaction: &mut T,
    receipts: &mut R,
) -> molten_node_host::error::Result<DispatchOutcome>
where
    T: WorldPromotionTransactionPort,
    R: WorldPromotionReceiptPort,
{
    let blocked = blocked_reservation(&reservation);
    transaction.update_reservation(&blocked)?;
    let canonical_receipt = canonical_reservation(&blocked)?;
    receipts.publish_promotion_receipt(&canonical_receipt)?;
    Ok(DispatchOutcome {
        decision: DispatchDecision::Blocked,
        reservation: blocked,
        attempt: None,
        issue_codes: issues.into_iter().map(|issue| format!("{issue:?}")).collect(),
        canonical_receipt,
    })
}
