//! Distributed semaphore and atomic counter transitions for [`super::ReplicatedCoordinationState`].

use alloc::collections::BTreeMap;

use super::MAX_REPLICATED_RESOURCES;
use super::ReplicatedCoordinationState;
use super::error::ReplicatedCoordinationError;
use super::fencing::require_non_empty;
use super::types::RaftFenceToken;
use super::types::ReplicatedCoordinationOutcome;
use super::types::ReplicatedSemaphoreGrant;
use super::types::ReplicatedSemaphoreState;
use super::types::SemaphoreAcquireParams;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// Canonical resource-key helper for semaphore-holder fencing high-water marks.
pub fn semaphore_resource_key(key: &str, holder: &str) -> String {
    format!("sem:{key}:{holder}")
}

impl ReplicatedCoordinationState {
    pub(super) fn apply_create_semaphore(
        &mut self,
        key: String,
        capacity: u64,
    ) -> Result<ReplicatedCoordinationOutcome, ReplicatedCoordinationError> {
        require_non_empty(&key, "semaphore.key")?;
        if capacity == 0 {
            return Err(ReplicatedCoordinationError::InvalidField("semaphore.capacity"));
        }
        if !self.semaphores.contains_key(&key) && self.semaphores.len() >= MAX_REPLICATED_RESOURCES {
            return Err(ReplicatedCoordinationError::CapacityExceeded("semaphores"));
        }
        self.semaphores.entry(key.clone()).and_modify(|sem| sem.capacity = capacity).or_insert_with(|| {
            ReplicatedSemaphoreState {
                capacity,
                holders: BTreeMap::new(),
            }
        });
        Ok(ReplicatedCoordinationOutcome::SemaphoreConfigured { key, capacity })
    }

    pub(super) fn apply_acquire_semaphore(
        &mut self,
        params: SemaphoreAcquireParams,
    ) -> Result<ReplicatedCoordinationOutcome, ReplicatedCoordinationError> {
        let SemaphoreAcquireParams {
            log_index,
            term,
            key,
            holder,
            permits,
            lease_ticks,
            now_tick,
        } = params;
        require_non_empty(&key, "semaphore.key")?;
        require_non_empty(&holder, "semaphore.holder")?;
        if permits == 0 {
            return Err(ReplicatedCoordinationError::InvalidField("semaphore.permits"));
        }
        if lease_ticks == 0 {
            return Err(ReplicatedCoordinationError::InvalidField("semaphore.lease_ticks"));
        }
        self.check_tick_monotonic(now_tick)?;
        let lease_expires_tick = now_tick
            .checked_add(lease_ticks)
            .ok_or(ReplicatedCoordinationError::InvalidField("semaphore.lease_ticks"))?;

        let available = self
            .semaphores
            .get(&key)
            .ok_or_else(|| ReplicatedCoordinationError::SemaphoreNotFound(key.clone()))?
            .available_at(now_tick);
        if permits > available {
            return Err(ReplicatedCoordinationError::InsufficientPermits {
                key,
                requested: permits,
                available,
            });
        }
        let next_seq = self.next_fence_sequence.max(1);
        next_seq.checked_add(1).ok_or(ReplicatedCoordinationError::SequenceOverflow)?;

        self.logical_tick = now_tick;
        self.reap_expired(now_tick);

        let resource = semaphore_resource_key(&key, &holder);
        let fence = self.mint_fence(&resource, log_index, term)?;
        if let Some(sem) = self.semaphores.get_mut(&key) {
            let existing_permits = sem.holders.get(&holder).map_or(0, |grant| grant.permits);
            sem.holders.insert(holder.clone(), ReplicatedSemaphoreGrant {
                permits: existing_permits.saturating_add(permits),
                fence,
                lease_expires_tick,
            });
        }
        Ok(ReplicatedCoordinationOutcome::SemaphoreGranted {
            key,
            holder,
            permits,
            fence,
            lease_expires_tick,
        })
    }

    pub(super) fn apply_release_semaphore(
        &mut self,
        key: String,
        holder: String,
        fence: RaftFenceToken,
    ) -> Result<ReplicatedCoordinationOutcome, ReplicatedCoordinationError> {
        require_non_empty(&key, "semaphore.key")?;
        require_non_empty(&holder, "semaphore.holder")?;
        let resource = semaphore_resource_key(&key, &holder);
        self.check_exact_hwm(&resource, fence)?;

        let sem = self
            .semaphores
            .get_mut(&key)
            .ok_or_else(|| ReplicatedCoordinationError::SemaphoreNotFound(key.clone()))?;
        let grant = sem.holders.get(&holder).ok_or_else(|| ReplicatedCoordinationError::SemaphoreGrantNotFound {
            key: key.clone(),
            holder: holder.clone(),
        })?;
        if grant.lease_expires_tick <= self.logical_tick {
            return Err(ReplicatedCoordinationError::SemaphoreGrantNotFound { key, holder });
        }
        if grant.fence != fence {
            return Err(ReplicatedCoordinationError::StaleFenceToken {
                resource,
                expected: grant.fence,
                presented: fence,
            });
        }
        sem.holders.remove(&holder);
        Ok(ReplicatedCoordinationOutcome::SemaphoreReleased { key, holder, fence })
    }

    pub(super) fn apply_counter_add(
        &mut self,
        key: String,
        delta: i64,
        fence_resource: Option<(String, RaftFenceToken)>,
    ) -> Result<ReplicatedCoordinationOutcome, ReplicatedCoordinationError> {
        require_non_empty(&key, "counter.key")?;
        if let Some((resource, presented)) = fence_resource {
            self.validate_fence(&resource, presented)?;
        }
        if !self.counters.contains_key(&key) && self.counters.len() >= MAX_REPLICATED_RESOURCES {
            return Err(ReplicatedCoordinationError::CapacityExceeded("counters"));
        }
        let current = self.counters.get(&key).copied().unwrap_or(0);
        let next = current
            .checked_add(delta)
            .ok_or_else(|| ReplicatedCoordinationError::CounterOverflow(key.clone()))?;
        self.counters.insert(key.clone(), next);
        Ok(ReplicatedCoordinationOutcome::CounterUpdated { key, value: next })
    }

    pub(super) fn apply_counter_cas(
        &mut self,
        key: String,
        expected: i64,
        next: i64,
    ) -> Result<ReplicatedCoordinationOutcome, ReplicatedCoordinationError> {
        require_non_empty(&key, "counter.key")?;
        if !self.counters.contains_key(&key) && self.counters.len() >= MAX_REPLICATED_RESOURCES {
            return Err(ReplicatedCoordinationError::CapacityExceeded("counters"));
        }
        let actual = self.counters.get(&key).copied().unwrap_or(0);
        if actual != expected {
            return Err(ReplicatedCoordinationError::CompareAndSwapMismatch { key, expected, actual });
        }
        self.counters.insert(key.clone(), next);
        Ok(ReplicatedCoordinationOutcome::CounterUpdated { key, value: next })
    }
}
