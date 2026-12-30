//! Distributed semaphore and atomic counter transitions for [`super::ReplicatedCoordinationState`].

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// Canonical resource-key helper for semaphore-holder fencing high-water marks.
pub fn semaphore_resource_key(key: &str, holder: &str) -> String {
    format!("sem:{key}:{holder}")
}

impl super::ReplicatedCoordinationState {
    pub(super) fn apply_create_semaphore(
        &mut self,
        key: String,
        capacity: u64,
    ) -> Result<super::types::ReplicatedCoordinationOutcome, super::error::ReplicatedCoordinationError> {
        super::fencing::require_non_empty(&key, "semaphore.key")?;
        if capacity == 0 {
            return Err(super::error::ReplicatedCoordinationError::InvalidField("semaphore.capacity"));
        }
        if !self.semaphores.contains_key(&key) && self.semaphores.len() >= super::MAX_REPLICATED_RESOURCES {
            return Err(super::error::ReplicatedCoordinationError::CapacityExceeded("semaphores"));
        }
        self.semaphores.entry(key.clone()).and_modify(|sem| sem.capacity = capacity).or_insert_with(|| {
            super::types::ReplicatedSemaphoreState {
                capacity,
                holders: alloc::collections::BTreeMap::new(),
            }
        });
        Ok(super::types::ReplicatedCoordinationOutcome::SemaphoreConfigured { key, capacity })
    }

    pub(super) fn apply_acquire_semaphore(
        &mut self,
        params: super::types::SemaphoreAcquireParams,
    ) -> Result<super::types::ReplicatedCoordinationOutcome, super::error::ReplicatedCoordinationError> {
        let super::types::SemaphoreAcquireParams {
            log_index,
            term,
            key,
            holder,
            permits,
            lease_ticks,
            now_tick,
        } = params;
        super::fencing::require_non_empty(&key, "semaphore.key")?;
        super::fencing::require_non_empty(&holder, "semaphore.holder")?;
        if permits == 0 {
            return Err(super::error::ReplicatedCoordinationError::InvalidField("semaphore.permits"));
        }
        if lease_ticks == 0 {
            return Err(super::error::ReplicatedCoordinationError::InvalidField("semaphore.lease_ticks"));
        }
        self.check_tick_monotonic(now_tick)?;
        let lease_expires_tick = now_tick
            .checked_add(lease_ticks)
            .ok_or(super::error::ReplicatedCoordinationError::InvalidField("semaphore.lease_ticks"))?;

        let available = self
            .semaphores
            .get(&key)
            .ok_or_else(|| super::error::ReplicatedCoordinationError::SemaphoreNotFound(key.clone()))?
            .available_at(now_tick);
        if permits > available {
            return Err(super::error::ReplicatedCoordinationError::InsufficientPermits {
                key,
                requested: permits,
                available,
            });
        }
        let next_seq = self.next_fence_sequence.max(1);
        next_seq.checked_add(1).ok_or(super::error::ReplicatedCoordinationError::SequenceOverflow)?;

        self.logical_tick = now_tick;
        self.reap_expired(now_tick);

        let resource = semaphore_resource_key(&key, &holder);
        let fence = self.mint_fence(&resource, log_index, term)?;
        if let Some(sem) = self.semaphores.get_mut(&key) {
            let existing_permits = sem.holders.get(&holder).map_or(0, |grant| grant.permits);
            sem.holders.insert(holder.clone(), super::types::ReplicatedSemaphoreGrant {
                permits: existing_permits.saturating_add(permits),
                fence,
                lease_expires_tick,
            });
        }
        Ok(super::types::ReplicatedCoordinationOutcome::SemaphoreGranted {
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
        fence: super::types::RaftFenceToken,
    ) -> Result<super::types::ReplicatedCoordinationOutcome, super::error::ReplicatedCoordinationError> {
        super::fencing::require_non_empty(&key, "semaphore.key")?;
        super::fencing::require_non_empty(&holder, "semaphore.holder")?;
        let resource = semaphore_resource_key(&key, &holder);
        self.check_exact_hwm(&resource, fence)?;

        let sem = self
            .semaphores
            .get_mut(&key)
            .ok_or_else(|| super::error::ReplicatedCoordinationError::SemaphoreNotFound(key.clone()))?;
        let grant = sem.holders.get(&holder).ok_or_else(|| {
            super::error::ReplicatedCoordinationError::SemaphoreGrantNotFound {
                key: key.clone(),
                holder: holder.clone(),
            }
        })?;
        if grant.lease_expires_tick <= self.logical_tick {
            return Err(super::error::ReplicatedCoordinationError::SemaphoreGrantNotFound { key, holder });
        }
        if grant.fence != fence {
            return Err(super::error::ReplicatedCoordinationError::StaleFenceToken {
                resource,
                expected: grant.fence,
                presented: fence,
            });
        }
        sem.holders.remove(&holder);
        Ok(super::types::ReplicatedCoordinationOutcome::SemaphoreReleased { key, holder, fence })
    }

    pub(super) fn apply_counter_add(
        &mut self,
        key: String,
        delta: i64,
        fence_resource: Option<(String, super::types::RaftFenceToken)>,
    ) -> Result<super::types::ReplicatedCoordinationOutcome, super::error::ReplicatedCoordinationError> {
        super::fencing::require_non_empty(&key, "counter.key")?;
        if let Some((resource, presented)) = fence_resource {
            self.validate_fence(&resource, presented)?;
        }
        if !self.counters.contains_key(&key) && self.counters.len() >= super::MAX_REPLICATED_RESOURCES {
            return Err(super::error::ReplicatedCoordinationError::CapacityExceeded("counters"));
        }
        let current = self.counters.get(&key).copied().unwrap_or(0);
        let next = current
            .checked_add(delta)
            .ok_or_else(|| super::error::ReplicatedCoordinationError::CounterOverflow(key.clone()))?;
        self.counters.insert(key.clone(), next);
        Ok(super::types::ReplicatedCoordinationOutcome::CounterUpdated { key, value: next })
    }

    pub(super) fn apply_counter_cas(
        &mut self,
        key: String,
        expected: i64,
        next: i64,
    ) -> Result<super::types::ReplicatedCoordinationOutcome, super::error::ReplicatedCoordinationError> {
        super::fencing::require_non_empty(&key, "counter.key")?;
        if !self.counters.contains_key(&key) && self.counters.len() >= super::MAX_REPLICATED_RESOURCES {
            return Err(super::error::ReplicatedCoordinationError::CapacityExceeded("counters"));
        }
        let actual = self.counters.get(&key).copied().unwrap_or(0);
        if actual != expected {
            return Err(super::error::ReplicatedCoordinationError::CompareAndSwapMismatch { key, expected, actual });
        }
        self.counters.insert(key.clone(), next);
        Ok(super::types::ReplicatedCoordinationOutcome::CounterUpdated { key, value: next })
    }
}
