//! Distributed mutex lock transitions for [`super::ReplicatedCoordinationState`].

use super::MAX_REPLICATED_RESOURCES;
use super::ReplicatedCoordinationState;
use super::error::ReplicatedCoordinationError;
use super::fencing::require_non_empty;
use super::types::RaftFenceToken;
use super::types::ReplicatedCoordinationOutcome;
use super::types::ReplicatedLockEntry;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// Canonical resource-key helper for lock fencing high-water marks.
pub fn lock_resource_key(key: &str) -> String {
    format!("lock:{key}")
}

impl ReplicatedCoordinationState {
    pub(super) fn apply_acquire_lock(
        &mut self,
        log_index: u64,
        term: u64,
        key: String,
        owner: String,
        lease_ticks: u64,
        now_tick: u64,
    ) -> Result<ReplicatedCoordinationOutcome, ReplicatedCoordinationError> {
        require_non_empty(&key, "lock.key")?;
        require_non_empty(&owner, "lock.owner")?;
        if lease_ticks == 0 {
            return Err(ReplicatedCoordinationError::InvalidField("lock.lease_ticks"));
        }
        self.check_tick_monotonic(now_tick)?;
        let lease_expires_tick = now_tick
            .checked_add(lease_ticks)
            .ok_or(ReplicatedCoordinationError::InvalidField("lock.lease_ticks"))?;

        if let Some(existing) = self.locks.get(&key)
            && existing.lease_expires_tick > now_tick
        {
            return Err(ReplicatedCoordinationError::LockHeldByOther {
                key,
                holder: existing.owner.clone(),
                lease_expires_tick: existing.lease_expires_tick,
            });
        }
        let live_lock_count = self
            .locks
            .iter()
            .filter(|(k, entry)| k.as_str() != key.as_str() && entry.lease_expires_tick > now_tick)
            .count();
        if live_lock_count >= MAX_REPLICATED_RESOURCES {
            return Err(ReplicatedCoordinationError::CapacityExceeded("locks"));
        }
        let next_seq = self.next_fence_sequence.max(1);
        next_seq.checked_add(1).ok_or(ReplicatedCoordinationError::SequenceOverflow)?;

        self.logical_tick = now_tick;
        self.reap_expired(now_tick);

        let resource = lock_resource_key(&key);
        let fence = self.mint_fence(&resource, log_index, term)?;
        self.locks.insert(key.clone(), ReplicatedLockEntry {
            owner: owner.clone(),
            fence,
            lease_expires_tick,
        });
        Ok(ReplicatedCoordinationOutcome::LockGranted {
            key,
            owner,
            fence,
            lease_expires_tick,
        })
    }

    pub(super) fn apply_renew_lock(
        &mut self,
        key: String,
        owner: String,
        fence: RaftFenceToken,
        lease_ticks: u64,
        now_tick: u64,
    ) -> Result<ReplicatedCoordinationOutcome, ReplicatedCoordinationError> {
        require_non_empty(&key, "lock.key")?;
        require_non_empty(&owner, "lock.owner")?;
        if lease_ticks == 0 {
            return Err(ReplicatedCoordinationError::InvalidField("lock.lease_ticks"));
        }
        self.check_tick_monotonic(now_tick)?;
        let lease_expires_tick = now_tick
            .checked_add(lease_ticks)
            .ok_or(ReplicatedCoordinationError::InvalidField("lock.lease_ticks"))?;

        let resource = lock_resource_key(&key);
        self.check_exact_hwm(&resource, fence)?;

        let entry = self.locks.get(&key).ok_or_else(|| ReplicatedCoordinationError::LockNotHeld(key.clone()))?;
        if entry.lease_expires_tick <= now_tick {
            return Err(ReplicatedCoordinationError::LockNotHeld(key));
        }
        if entry.fence != fence {
            return Err(ReplicatedCoordinationError::StaleFenceToken {
                resource,
                expected: entry.fence,
                presented: fence,
            });
        }
        if entry.owner != owner {
            return Err(ReplicatedCoordinationError::OwnerMismatch {
                expected: entry.owner.clone(),
                presented: owner,
            });
        }

        self.logical_tick = now_tick;
        self.reap_expired(now_tick);
        if let Some(live) = self.locks.get_mut(&key) {
            live.lease_expires_tick = lease_expires_tick;
        }
        Ok(ReplicatedCoordinationOutcome::LockGranted {
            key,
            owner,
            fence,
            lease_expires_tick,
        })
    }

    pub(super) fn apply_release_lock(
        &mut self,
        key: String,
        owner: String,
        fence: RaftFenceToken,
    ) -> Result<ReplicatedCoordinationOutcome, ReplicatedCoordinationError> {
        require_non_empty(&key, "lock.key")?;
        require_non_empty(&owner, "lock.owner")?;
        let resource = lock_resource_key(&key);
        self.check_exact_hwm(&resource, fence)?;

        let existing = self.locks.get(&key).ok_or_else(|| ReplicatedCoordinationError::LockNotHeld(key.clone()))?;
        if existing.lease_expires_tick <= self.logical_tick {
            return Err(ReplicatedCoordinationError::LockNotHeld(key));
        }
        if existing.fence != fence {
            return Err(ReplicatedCoordinationError::StaleFenceToken {
                resource,
                expected: existing.fence,
                presented: fence,
            });
        }
        if existing.owner != owner {
            return Err(ReplicatedCoordinationError::OwnerMismatch {
                expected: existing.owner.clone(),
                presented: owner,
            });
        }
        self.locks.remove(&key);
        Ok(ReplicatedCoordinationOutcome::LockReleased { key, owner, fence })
    }
}
