//! Fencing token validation, monotonic tick checks, and deterministic lease reaping.

use super::ReplicatedCoordinationState;
use super::error::ReplicatedCoordinationError;
use super::semaphores::semaphore_resource_key;
use super::types::ExpiredLeasesSummary;
use super::types::RaftFenceToken;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

impl ReplicatedCoordinationState {
    /// Validate that a caller's `presented` fencing token exactly matches the minted monotonic
    /// high-water mark for `resource_key` AND that the resource currently has a live, non-expired
    /// holder carrying that exact fence token.
    ///
    /// Rejects stale tokens (`presented < highest`), forged future tokens (`presented > highest`),
    /// and tokens whose lock, election, or semaphore lease has already been released or expired.
    pub fn validate_fence(
        &self,
        resource_key: &str,
        presented: RaftFenceToken,
    ) -> Result<(), ReplicatedCoordinationError> {
        let Some(&highest) = self.highest_fence_by_resource.get(resource_key) else {
            return Err(ReplicatedCoordinationError::StaleFenceToken {
                resource: resource_key.to_owned(),
                expected: RaftFenceToken::ZERO,
                presented,
            });
        };
        if presented != highest {
            return Err(ReplicatedCoordinationError::StaleFenceToken {
                resource: resource_key.to_owned(),
                expected: highest,
                presented,
            });
        }
        if !self.has_live_holder_with_fence(resource_key, presented) {
            return Err(ReplicatedCoordinationError::StaleFenceToken {
                resource: resource_key.to_owned(),
                expected: highest,
                presented,
            });
        }
        Ok(())
    }

    fn has_live_holder_with_fence(&self, resource_key: &str, fence: RaftFenceToken) -> bool {
        if let Some(lock_key) = resource_key.strip_prefix("lock:") {
            return self
                .locks
                .get(lock_key)
                .is_some_and(|entry| entry.fence == fence && entry.lease_expires_tick > self.logical_tick);
        }
        if let Some(group) = resource_key.strip_prefix("election:") {
            return self
                .elections
                .get(group)
                .is_some_and(|entry| entry.fence == fence && entry.lease_expires_tick > self.logical_tick);
        }
        if resource_key.starts_with("sem:") {
            return self.semaphores.iter().any(|(key, sem)| {
                sem.holders.iter().any(|(holder, grant)| {
                    semaphore_resource_key(key, holder) == resource_key
                        && grant.fence == fence
                        && grant.lease_expires_tick > self.logical_tick
                })
            });
        }
        false
    }

    pub(super) fn check_exact_hwm(
        &self,
        resource_key: &str,
        presented: RaftFenceToken,
    ) -> Result<(), ReplicatedCoordinationError> {
        let Some(&highest) = self.highest_fence_by_resource.get(resource_key) else {
            return Err(ReplicatedCoordinationError::StaleFenceToken {
                resource: resource_key.to_owned(),
                expected: RaftFenceToken::ZERO,
                presented,
            });
        };
        if presented != highest {
            return Err(ReplicatedCoordinationError::StaleFenceToken {
                resource: resource_key.to_owned(),
                expected: highest,
                presented,
            });
        }
        Ok(())
    }

    pub(super) fn check_tick_monotonic(&self, now_tick: u64) -> Result<(), ReplicatedCoordinationError> {
        if now_tick < self.logical_tick {
            return Err(ReplicatedCoordinationError::TickRegression {
                current_tick: self.logical_tick,
                presented_tick: now_tick,
            });
        }
        Ok(())
    }

    pub(super) fn advance_tick(&mut self, now_tick: u64) -> Result<(), ReplicatedCoordinationError> {
        if now_tick < self.logical_tick {
            return Err(ReplicatedCoordinationError::TickRegression {
                current_tick: self.logical_tick,
                presented_tick: now_tick,
            });
        }
        self.logical_tick = now_tick;
        Ok(())
    }

    pub(super) fn mint_fence(
        &mut self,
        resource_key: &str,
        log_index: u64,
        term: u64,
    ) -> Result<RaftFenceToken, ReplicatedCoordinationError> {
        let sequence = self.next_fence_sequence.max(1);
        self.next_fence_sequence = sequence.checked_add(1).ok_or(ReplicatedCoordinationError::SequenceOverflow)?;
        let token = RaftFenceToken {
            term,
            log_index,
            sequence,
        };
        self.highest_fence_by_resource.insert(resource_key.to_owned(), token);
        Ok(token)
    }

    pub(super) fn reap_expired(&mut self, now_tick: u64) -> ExpiredLeasesSummary {
        let mut summary = ExpiredLeasesSummary {
            now_tick,
            ..ExpiredLeasesSummary::default()
        };

        let expired_locks: Vec<String> = self
            .locks
            .iter()
            .filter(|(_, entry)| entry.lease_expires_tick <= now_tick)
            .map(|(key, _)| key.clone())
            .collect();
        for key in expired_locks {
            self.locks.remove(&key);
            summary.expired_locks.push(key);
        }

        for (sem_key, sem) in &mut self.semaphores {
            let expired_holders: Vec<String> = sem
                .holders
                .iter()
                .filter(|(_, grant)| grant.lease_expires_tick <= now_tick)
                .map(|(holder, _)| holder.clone())
                .collect();
            for holder in expired_holders {
                sem.holders.remove(&holder);
                summary.expired_semaphore_holders.push((sem_key.clone(), holder));
            }
        }

        let expired_elections: Vec<String> = self
            .elections
            .iter()
            .filter(|(_, entry)| entry.lease_expires_tick <= now_tick)
            .map(|(group, _)| group.clone())
            .collect();
        for group in expired_elections {
            self.elections.remove(&group);
            summary.expired_elections.push(group);
        }

        summary
    }
}

pub(super) fn require_non_empty(value: &str, field: &'static str) -> Result<(), ReplicatedCoordinationError> {
    if value.trim().is_empty() {
        return Err(ReplicatedCoordinationError::InvalidField(field));
    }
    Ok(())
}
