use molten_core::world_promotion::*;
use redb::ReadableTable;

use super::*;

pub(super) fn read_reservation(
    database: &redb::Database,
    reservation_ref: &WorldReleaseReservationRef,
) -> molten_node_host::error::Result<Option<RolloutReleaseReservation>> {
    let read = database.begin_read().map_err(store_error)?;
    let table = read.open_table(RESERVATIONS_TABLE).map_err(store_error)?;
    table
        .get(reservation_ref.as_str())
        .map_err(store_error)?
        .map(|guard| crate::parse_reservation(guard.value()))
        .transpose()
}

/// Every stored attempt in attempt-reference order. Dispatch records one attempt per reservation
/// (its initial attempt identity), so the reservation bound also bounds this scan's result.
pub(super) fn list_attempts(database: &redb::Database) -> molten_node_host::error::Result<Vec<RolloutAttemptRecord>> {
    let read = database.begin_read().map_err(store_error)?;
    let table = read.open_table(ATTEMPTS_TABLE).map_err(store_error)?;
    let mut attempts = Vec::with_capacity(MAX_WORLD_PROMOTION_INTENTS);
    for entry in table.iter().map_err(store_error)? {
        if attempts.len() >= MAX_WORLD_PROMOTION_INTENTS {
            return Err(invalid("world attempts exceed the reservation bound"));
        }
        let (_key, value) = entry.map_err(store_error)?;
        attempts.push(crate::parse_attempt(value.value())?);
    }
    Ok(attempts)
}

pub(super) fn list_reservations(
    database: &redb::Database,
) -> molten_node_host::error::Result<Vec<RolloutReleaseReservation>> {
    let read = database.begin_read().map_err(store_error)?;
    let table = read.open_table(RESERVATIONS_TABLE).map_err(store_error)?;
    let mut reservations = Vec::with_capacity(MAX_WORLD_PROMOTION_INTENTS);
    for entry in table.iter().map_err(store_error)? {
        if reservations.len() >= MAX_WORLD_PROMOTION_INTENTS {
            return Err(invalid("world reservation inventory exceeds its bound"));
        }
        let (_key, value) = entry.map_err(store_error)?;
        reservations.push(crate::parse_reservation(value.value())?);
    }
    reservations.sort_by(|left, right| left.reservation_ref.cmp(&right.reservation_ref));
    Ok(reservations)
}

pub(super) fn claim_reservation(
    database: &redb::Database,
    reservation_ref: &WorldReleaseReservationRef,
) -> molten_node_host::error::Result<Option<RolloutReleaseReservation>> {
    let write = database.begin_write().map_err(store_error)?;
    let current = {
        let table = write.open_table(RESERVATIONS_TABLE).map_err(store_error)?;
        table.get(reservation_ref.as_str()).map_err(store_error)?.map(|guard| guard.value().to_vec())
    };
    let Some(bytes) = current else {
        return Ok(None);
    };
    let mut reservation = crate::parse_reservation(&bytes)?;
    if reservation.state == RolloutReleaseState::Claimed {
        return Ok(Some(reservation));
    }
    if reservation.state != RolloutReleaseState::Committed {
        return Err(invalid("only a committed world reservation can be claimed"));
    }
    reservation.state = RolloutReleaseState::Claimed;
    let canonical = crate::canonical_reservation(&reservation)?;
    {
        let mut table = write.open_table(RESERVATIONS_TABLE).map_err(store_error)?;
        table
            .insert(reservation.reservation_ref.as_str(), canonical.bytes.as_slice())
            .map_err(store_error)?;
    }
    write.commit().map_err(store_error)?;
    Ok(Some(reservation))
}

pub(super) fn update_reservation(
    database: &redb::Database,
    reservation: &RolloutReleaseReservation,
) -> molten_node_host::error::Result<()> {
    let write = database.begin_write().map_err(store_error)?;
    write_reservation_transition(&write, reservation)?;
    write.commit().map_err(store_error)
}

pub(super) fn store_attempt(
    database: &redb::Database,
    attempt: &RolloutAttemptRecord,
) -> molten_node_host::error::Result<()> {
    let write = database.begin_write().map_err(store_error)?;
    write_attempt(&write, attempt)?;
    write.commit().map_err(store_error)
}

/// Writes a reservation transition and its attempt record in one write transaction: either both
/// become durable or neither does.
// r[impl molten.world_commit.promotion_atomic_dispatch_and_readback]
pub(super) fn record_attempt_transition(
    database: &redb::Database,
    reservation: &RolloutReleaseReservation,
    attempt: &RolloutAttemptRecord,
) -> molten_node_host::error::Result<()> {
    if attempt.reservation_ref != reservation.reservation_ref {
        return Err(invalid("world attempt names another reservation"));
    }
    let write = database.begin_write().map_err(store_error)?;
    write_reservation_transition(&write, reservation)?;
    write_attempt(&write, attempt)?;
    write.commit().map_err(store_error)
}

pub(super) fn read_attempt(
    database: &redb::Database,
    attempt_ref: &WorldReleaseAttemptRef,
) -> molten_node_host::error::Result<Option<RolloutAttemptRecord>> {
    let read = database.begin_read().map_err(store_error)?;
    let table = read.open_table(ATTEMPTS_TABLE).map_err(store_error)?;
    table
        .get(attempt_ref.as_str())
        .map_err(store_error)?
        .map(|guard| crate::parse_attempt(guard.value()))
        .transpose()
}

pub(super) fn observe_live(
    database: &redb::Database,
    branch_id: &molten_core::world_head::TipBranchId,
    nonce: &RolloutPermitNonce,
) -> molten_node_host::error::Result<RolloutLiveFacts> {
    let read = database.begin_read().map_err(store_error)?;
    let head = {
        let heads = read.open_table(WORLD_HEADS_TABLE).map_err(store_error)?;
        heads
            .get(branch_id.as_str())
            .map_err(store_error)?
            .map(|guard| molten_world_head::parse_canonical_world_head_state(guard.value()))
            .transpose()?
    };
    let consumed = read.open_table(CONSUMED_GRANTS_TABLE).map_err(store_error)?;
    Ok(RolloutLiveFacts {
        head,
        grant_nonce_consumed: consumed.get(nonce.as_str()).map_err(store_error)?.is_some(),
    })
}

/// Applies one validated operator mutation in one write transaction. The live head must still be
/// the head the grant was validated against and the grant nonce must still be unconsumed; the
/// nonce is consumed together with the reservation and attempt writes.
// r[impl molten.world_commit.promotion_authority_action_and_canonical_binding]
// r[impl molten.world_commit.promotion_atomic_dispatch_and_readback]
pub(super) fn apply_operator_mutation(
    database: &redb::Database,
    mutation: &crate::WorldOperatorMutation,
) -> molten_node_host::error::Result<()> {
    if let (Some(reservation), Some(attempt)) = (&mutation.reservation, &mutation.attempt)
        && attempt.reservation_ref != reservation.reservation_ref
    {
        return Err(invalid("world attempt names another reservation"));
    }
    let canonical_grant = crate::canonical_promotion_grant(&mutation.grant)?;
    let write = database.begin_write().map_err(store_error)?;
    let live_head = {
        let heads = write.open_table(WORLD_HEADS_TABLE).map_err(store_error)?;
        heads
            .get(mutation.grant.branch_id.as_str())
            .map_err(store_error)?
            .map(|guard| molten_world_head::parse_canonical_world_head_state(guard.value()))
            .transpose()?
    };
    if live_head.as_ref() != Some(&mutation.validated_head) {
        return Err(invalid("world operator authority denied: the branch head changed after validation"));
    }
    consume_grant(&write, &mutation.grant.nonce, &canonical_grant.bytes)?;
    if let Some(reservation) = &mutation.reservation {
        write_reservation_transition(&write, reservation)?;
    }
    if let Some(attempt) = &mutation.attempt {
        write_attempt(&write, attempt)?;
    }
    write.commit().map_err(store_error)
}

/// Records a grant nonce as consumed by `grant_bytes`; a nonce already consumed is denied.
pub(super) fn consume_grant(
    write: &redb::WriteTransaction,
    nonce: &RolloutPermitNonce,
    grant_bytes: &[u8],
) -> molten_node_host::error::Result<()> {
    let mut consumed = write.open_table(CONSUMED_GRANTS_TABLE).map_err(store_error)?;
    if consumed.get(nonce.as_str()).map_err(store_error)?.is_some() {
        return Err(invalid(format!("world promotion authority denied: {:?}", [RolloutIssue::AuthorityNonceConsumed])));
    }
    consumed.insert(nonce.as_str(), grant_bytes).map_err(store_error)?;
    Ok(())
}

/// Validates one reservation transition against the stored record inside `write`: the record
/// must exist, every identity field must be unchanged, and the state change must be allowed.
// r[impl molten.world_commit.promotion_atomic_dispatch_and_readback]
fn write_reservation_transition(
    write: &redb::WriteTransaction,
    reservation: &RolloutReleaseReservation,
) -> molten_node_host::error::Result<()> {
    let mut table = write.open_table(RESERVATIONS_TABLE).map_err(store_error)?;
    let current = table
        .get(reservation.reservation_ref.as_str())
        .map_err(store_error)?
        .map(|guard| guard.value().to_vec())
        .ok_or_else(|| invalid("world reservation is missing"))?;
    let observed = crate::parse_reservation(&current)?;
    if !is_same_reservation_identity(&observed, reservation) {
        return Err(invalid("world reservation identity fields are immutable"));
    }
    if !allowed_transition(observed.state, reservation.state) {
        return Err(invalid("world reservation state transition is invalid"));
    }
    let canonical = crate::canonical_reservation(reservation)?;
    table
        .insert(reservation.reservation_ref.as_str(), canonical.bytes.as_slice())
        .map_err(store_error)?;
    Ok(())
}

fn write_attempt(
    write: &redb::WriteTransaction,
    attempt: &RolloutAttemptRecord,
) -> molten_node_host::error::Result<()> {
    let canonical = crate::canonical_attempt(attempt)?;
    let mut table = write.open_table(ATTEMPTS_TABLE).map_err(store_error)?;
    let existing = table.get(attempt.attempt_ref.as_str()).map_err(store_error)?.map(|guard| guard.value().to_vec());
    if let Some(existing) = existing {
        if existing == canonical.bytes {
            return Ok(());
        }
        let observed = crate::parse_attempt(&existing)?;
        if observed.reservation_ref != attempt.reservation_ref
            || !allowed_attempt_transition(observed.state, attempt.state)
        {
            return Err(invalid("world attempt record conflicts with durable bytes"));
        }
    }
    table.insert(attempt.attempt_ref.as_str(), canonical.bytes.as_slice()).map_err(store_error)?;
    Ok(())
}

/// True when two reservation records differ at most in their mutable state.
pub(super) fn is_same_reservation_identity(
    left: &RolloutReleaseReservation,
    right: &RolloutReleaseReservation,
) -> bool {
    left.reservation_ref == right.reservation_ref
        && left.promotion_ref == right.promotion_ref
        && left.operation_ref == right.operation_ref
        && left.candidate_head == right.candidate_head
        && left.intent_ref == right.intent_ref
        && left.semantic_ref == right.semantic_ref
        && left.handler_ref == right.handler_ref
        && left.adapter_ref == right.adapter_ref
        && left.generation == right.generation
}

fn allowed_attempt_transition(before: RolloutReleaseState, after: RolloutReleaseState) -> bool {
    before == after
        || matches!(
            (before, after),
            (RolloutReleaseState::Attempting, RolloutReleaseState::Observed)
                | (RolloutReleaseState::Attempting, RolloutReleaseState::Uncertain)
                | (RolloutReleaseState::Attempting, RolloutReleaseState::Conflict)
                | (RolloutReleaseState::Observed, RolloutReleaseState::Acknowledged)
                | (RolloutReleaseState::Uncertain, RolloutReleaseState::Reconciled)
                | (RolloutReleaseState::Uncertain, RolloutReleaseState::Abandoned)
        )
}

fn allowed_transition(before: RolloutReleaseState, after: RolloutReleaseState) -> bool {
    before == after
        || matches!(
            (before, after),
            (RolloutReleaseState::Committed, RolloutReleaseState::Claimed)
                | (RolloutReleaseState::Committed, RolloutReleaseState::Blocked)
                | (RolloutReleaseState::Committed, RolloutReleaseState::Denied)
                | (RolloutReleaseState::Claimed, RolloutReleaseState::Attempting)
                | (RolloutReleaseState::Claimed, RolloutReleaseState::Blocked)
                | (RolloutReleaseState::Attempting, RolloutReleaseState::Observed)
                | (RolloutReleaseState::Attempting, RolloutReleaseState::Uncertain)
                | (RolloutReleaseState::Attempting, RolloutReleaseState::Conflict)
                | (RolloutReleaseState::Observed, RolloutReleaseState::Acknowledged)
                | (RolloutReleaseState::Uncertain, RolloutReleaseState::Reconciled)
                | (RolloutReleaseState::Uncertain, RolloutReleaseState::Abandoned)
                | (RolloutReleaseState::Blocked, RolloutReleaseState::Denied)
        )
}

fn invalid(msg: impl Into<String>) -> molten_node_host::error::Failure {
    molten_node_host::error::Failure::invalid_harness(msg)
}
