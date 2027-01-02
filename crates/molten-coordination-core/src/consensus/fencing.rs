//! Fencing token validation, monotonic tick checks, and deterministic lease reaping.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

impl super::ReplicatedControlState {
    /// Validate that a caller's `presented` fencing token exactly matches the minted monotonic
    /// high-water mark for `resource_key` AND that the resource currently has a live, non-expired
    /// holder carrying that exact fence token.
    ///
    /// Rejects stale tokens (`presented < highest`), forged future tokens (`presented > highest`),
    /// and tokens whose lock, election, or semaphore lease has already been released or expired.
    pub fn validate_fence(
        &self,
        resource_key: &str,
        presented: super::types::RaftFenceToken,
    ) -> Result<(), super::fault::ReplicatedControlError> {
        self.check_exact_hwm(resource_key, presented)?;
        if !self.has_live_holder_with_fence(resource_key, presented) {
            return Err(super::fault::ReplicatedControlError::StaleFenceToken {
                resource: resource_key.to_owned(),
                expected: presented,
                presented,
            });
        }
        Ok(())
    }

    fn has_live_holder_with_fence(&self, resource_key: &str, fence: super::types::RaftFenceToken) -> bool {
        debug_assert!(!resource_key.is_empty());
        debug_assert!(fence.sequence > 0);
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
                    super::semaphores::semaphore_resource_key(super::types::SemaphoreHolder { key, holder })
                        == resource_key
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
        presented: super::types::RaftFenceToken,
    ) -> Result<(), super::fault::ReplicatedControlError> {
        let Some(&highest) = self.highest_fence_by_resource.get(resource_key) else {
            return Err(super::fault::ReplicatedControlError::StaleFenceToken {
                resource: resource_key.to_owned(),
                expected: super::types::RaftFenceToken::ZERO,
                presented,
            });
        };
        if presented != highest {
            return Err(super::fault::ReplicatedControlError::StaleFenceToken {
                resource: resource_key.to_owned(),
                expected: highest,
                presented,
            });
        }
        Ok(())
    }

    pub(super) fn check_tick_monotonic(&self, now_tick: u64) -> Result<(), super::fault::ReplicatedControlError> {
        if now_tick < self.logical_tick {
            return Err(super::fault::ReplicatedControlError::TickRegression {
                current_tick: self.logical_tick,
                presented_tick: now_tick,
            });
        }
        Ok(())
    }

    pub(super) fn advance_tick(&mut self, now_tick: u64) -> Result<(), super::fault::ReplicatedControlError> {
        if now_tick < self.logical_tick {
            return Err(super::fault::ReplicatedControlError::TickRegression {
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
        position: super::types::LogEntryPosition,
    ) -> Result<super::types::RaftFenceToken, super::fault::ReplicatedControlError> {
        let sequence = self.next_fence_sequence.max(1);
        self.next_fence_sequence =
            sequence.checked_add(1).ok_or(super::fault::ReplicatedControlError::SequenceOverflow)?;
        let token = super::types::RaftFenceToken {
            term: position.term,
            log_index: position.log_index,
            sequence,
        };
        self.highest_fence_by_resource.insert(resource_key.to_owned(), token);
        Ok(token)
    }

    pub(super) fn reap_expired(&mut self, now_tick: u64) -> super::types::ExpiredLeasesSummary {
        let mut summary = super::types::ExpiredLeasesSummary {
            now_tick,
            ..super::types::ExpiredLeasesSummary::default()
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
        debug_assert_eq!(summary.now_tick, now_tick);
        debug_assert!(self.locks.values().all(|entry| entry.lease_expires_tick > now_tick));

        summary
    }
}

#[derive(Clone, Copy)]
pub(super) struct FieldName(pub(super) &'static str);

pub(super) fn require_non_empty(value: &str, field: FieldName) -> Result<(), super::fault::ReplicatedControlError> {
    if value.trim().is_empty() {
        return Err(super::fault::ReplicatedControlError::InvalidField(field.0));
    }
    Ok(())
}
