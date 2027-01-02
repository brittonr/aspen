//! Distributed semaphore and atomic counter transitions for [`super::ReplicatedControlState`].

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// Canonical resource-key helper for semaphore-holder fencing high-water marks.
pub fn semaphore_resource_key(holder: super::types::SemaphoreHolder<'_>) -> String {
    format!("sem:{}:{}", holder.key, holder.holder)
}

pub(super) struct SemaphoreReleaseInput {
    pub(super) key: String,
    pub(super) holder: String,
    pub(super) fence: super::types::RaftFenceToken,
}

pub(super) struct CounterCasInput {
    pub(super) key: String,
    pub(super) expected: i64,
    pub(super) next: i64,
}

pub(super) fn apply_create_semaphore(
    state: &mut super::ReplicatedControlState,
    key: String,
    max_permits: u64,
) -> Result<super::types::ReplicatedControlOutcome, super::fault::ReplicatedControlError> {
    super::fencing::require_non_empty(&key, super::fencing::FieldName("semaphore.key"))?;
    if max_permits == 0 {
        return Err(super::fault::ReplicatedControlError::InvalidField("semaphore.capacity"));
    }
    if !state.semaphores.contains_key(&key) && state.semaphores.len() >= super::MAX_REPLICATED_RESOURCES {
        return Err(super::fault::ReplicatedControlError::CapacityExceeded("semaphores"));
    }
    state
        .semaphores
        .entry(key.clone())
        .and_modify(|sem| sem.max_permits = max_permits)
        .or_insert_with(|| super::types::ReplicatedSemaphoreState {
            max_permits,
            holders: alloc::collections::BTreeMap::new(),
        });
    Ok(super::types::ReplicatedControlOutcome::SemaphoreConfigured { key, max_permits })
}

pub(super) fn apply_acquire_semaphore(
    state: &mut super::ReplicatedControlState,
    params: super::types::SemaphoreAcquireParams,
) -> Result<super::types::ReplicatedControlOutcome, super::fault::ReplicatedControlError> {
    let super::types::SemaphoreAcquireParams {
        log_index,
        term,
        key,
        holder,
        permits,
        lease_ticks,
        now_tick,
    } = params;
    super::fencing::require_non_empty(&key, super::fencing::FieldName("semaphore.key"))?;
    super::fencing::require_non_empty(&holder, super::fencing::FieldName("semaphore.holder"))?;
    if permits == 0 {
        return Err(super::fault::ReplicatedControlError::InvalidField("semaphore.permits"));
    }
    if lease_ticks == 0 {
        return Err(super::fault::ReplicatedControlError::InvalidField("semaphore.lease_ticks"));
    }
    state.check_tick_monotonic(now_tick)?;
    let lease_expires_tick = now_tick
        .checked_add(lease_ticks)
        .ok_or(super::fault::ReplicatedControlError::InvalidField("semaphore.lease_ticks"))?;

    let available = state
        .semaphores
        .get(&key)
        .ok_or_else(|| super::fault::ReplicatedControlError::SemaphoreNotFound(key.clone()))?
        .available_at(now_tick);
    if permits > available {
        return Err(super::fault::ReplicatedControlError::InsufficientPermits {
            key,
            requested: permits,
            available,
        });
    }
    let next_seq = state.next_fence_sequence.max(1);
    next_seq.checked_add(1).ok_or(super::fault::ReplicatedControlError::SequenceOverflow)?;

    state.logical_tick = now_tick;
    state.reap_expired(now_tick);

    let resource = semaphore_resource_key(super::types::SemaphoreHolder {
        key: &key,
        holder: &holder,
    });
    let fence = state.mint_fence(&resource, super::types::LogEntryPosition { log_index, term })?;
    if let Some(sem) = state.semaphores.get_mut(&key) {
        let existing_permits = sem.holders.get(&holder).map_or(0, |grant| grant.permits);
        sem.holders.insert(holder.clone(), super::types::ReplicatedSemaphoreGrant {
            permits: existing_permits.saturating_add(permits),
            fence,
            lease_expires_tick,
        });
    }
    debug_assert!(lease_expires_tick > now_tick);
    debug_assert_eq!(state.logical_tick, now_tick);
    Ok(super::types::ReplicatedControlOutcome::SemaphoreGranted {
        key,
        holder,
        permits,
        fence,
        lease_expires_tick,
    })
}

pub(super) fn apply_release_semaphore(
    state: &mut super::ReplicatedControlState,
    release: SemaphoreReleaseInput,
) -> Result<super::types::ReplicatedControlOutcome, super::fault::ReplicatedControlError> {
    let SemaphoreReleaseInput { key, holder, fence } = release;
    super::fencing::require_non_empty(&key, super::fencing::FieldName("semaphore.key"))?;
    super::fencing::require_non_empty(&holder, super::fencing::FieldName("semaphore.holder"))?;
    let resource = semaphore_resource_key(super::types::SemaphoreHolder {
        key: &key,
        holder: &holder,
    });
    state.check_exact_hwm(&resource, fence)?;

    let sem = state
        .semaphores
        .get_mut(&key)
        .ok_or_else(|| super::fault::ReplicatedControlError::SemaphoreNotFound(key.clone()))?;
    let grant =
        sem.holders
            .get(&holder)
            .ok_or_else(|| super::fault::ReplicatedControlError::SemaphoreGrantNotFound {
                key: key.clone(),
                holder: holder.clone(),
            })?;
    if grant.lease_expires_tick <= state.logical_tick {
        return Err(super::fault::ReplicatedControlError::SemaphoreGrantNotFound { key, holder });
    }
    if grant.fence != fence {
        return Err(super::fault::ReplicatedControlError::StaleFenceToken {
            resource,
            expected: grant.fence,
            presented: fence,
        });
    }
    sem.holders.remove(&holder);
    debug_assert!(!sem.holders.contains_key(&holder));
    debug_assert!(!key.is_empty());
    Ok(super::types::ReplicatedControlOutcome::SemaphoreReleased { key, holder, fence })
}

pub(super) fn apply_counter_add(
    state: &mut super::ReplicatedControlState,
    key: String,
    delta: i64,
    fence_resource: Option<(String, super::types::RaftFenceToken)>,
) -> Result<super::types::ReplicatedControlOutcome, super::fault::ReplicatedControlError> {
    super::fencing::require_non_empty(&key, super::fencing::FieldName("counter.key"))?;
    if let Some((resource, presented)) = fence_resource {
        state.validate_fence(&resource, presented)?;
    }
    if !state.counters.contains_key(&key) && state.counters.len() >= super::MAX_REPLICATED_RESOURCES {
        return Err(super::fault::ReplicatedControlError::CapacityExceeded("counters"));
    }
    let current = state.counters.get(&key).copied().unwrap_or(0);
    let next = current
        .checked_add(delta)
        .ok_or_else(|| super::fault::ReplicatedControlError::CounterOverflow(key.clone()))?;
    state.counters.insert(key.clone(), next);
    Ok(super::types::ReplicatedControlOutcome::CounterUpdated { key, value: next })
}

pub(super) fn apply_counter_cas(
    state: &mut super::ReplicatedControlState,
    cas: CounterCasInput,
) -> Result<super::types::ReplicatedControlOutcome, super::fault::ReplicatedControlError> {
    let CounterCasInput { key, expected, next } = cas;
    super::fencing::require_non_empty(&key, super::fencing::FieldName("counter.key"))?;
    if !state.counters.contains_key(&key) && state.counters.len() >= super::MAX_REPLICATED_RESOURCES {
        return Err(super::fault::ReplicatedControlError::CapacityExceeded("counters"));
    }
    let actual = state.counters.get(&key).copied().unwrap_or(0);
    if actual != expected {
        return Err(super::fault::ReplicatedControlError::CompareAndSwapMismatch { key, expected, actual });
    }
    state.counters.insert(key.clone(), next);
    Ok(super::types::ReplicatedControlOutcome::CounterUpdated { key, value: next })
}
