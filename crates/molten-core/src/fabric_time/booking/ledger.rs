//! Worker selection, capacity reconciliation, and operator readback over reservation state.

#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
pub(super) fn select_worker(
    state: &super::ReservationState_,
    requirements: super::ResourceRequirements,
) -> Option<usize> {
    state
        .workers
        .iter()
        .position(|worker| worker.units >= requirements.units && worker.bytes >= requirements.bytes)
}

/// Pool bounds hold and the pool's reserved and allocated quantities reconcile
/// exactly with the reservations still holding capacity (`Committed` or `Stale`).
pub(super) fn capacity_invariant_holds(state: &super::ReservationState_) -> bool {
    let pool = state.pool;
    let is_bounded = pool.reserved_units <= pool.total_units
        && pool.reserved_bytes <= pool.total_bytes
        && pool.allocated_units <= pool.reserved_units
        && pool.allocated_bytes <= pool.reserved_bytes;
    is_bounded
        && held_capacity(state).is_some_and(|held| {
            held.units == pool.reserved_units
                && held.bytes == pool.reserved_bytes
                && held.units == pool.allocated_units
                && held.bytes == pool.allocated_bytes
        })
}

/// Sum of the requirements behind reservations that still hold capacity.
fn held_capacity(state: &super::ReservationState_) -> Option<super::ResourceRequirements> {
    state
        .reservations
        .iter()
        .filter(|record| record.state != super::ReservationState::Released)
        .try_fold(super::ResourceRequirements { units: 0, bytes: 0 }, |held, record| {
            Some(super::ResourceRequirements {
                units: held.units.checked_add(record.requirements.units)?,
                bytes: held.bytes.checked_add(record.requirements.bytes)?,
            })
        })
}

/// Reservations by job, for bounded operator readback.
pub fn reservations_by_job(
    state: &super::ReservationState_,
) -> alloc::collections::BTreeMap<&str, &super::ReservationRecord> {
    state.reservations.iter().map(|record| (record.job_id.as_str(), record)).collect()
}
