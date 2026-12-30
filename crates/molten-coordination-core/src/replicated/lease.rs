//! Shared exclusive-lease transitions for distributed mutex locks and leader elections.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// Canonical resource-key helper for lock fencing high-water marks.
pub fn lock_resource_key(key: &str) -> String {
    format!("lock:{key}")
}

/// Canonical resource-key helper for leader-election fencing high-water marks.
pub fn election_resource_key(group: &str) -> String {
    format!("election:{group}")
}

#[derive(Clone, Copy)]
pub(super) enum ExclusiveLeaseKind {
    Lock,
    Election,
}

pub(super) struct ExclusiveLeaseAcquire {
    pub(super) log_index: u64,
    pub(super) term: u64,
    pub(super) key: String,
    pub(super) holder: String,
    pub(super) lease_ticks: u64,
    pub(super) now_tick: u64,
}

pub(super) struct ExclusiveLeaseRenew {
    pub(super) key: String,
    pub(super) holder: String,
    pub(super) fence: super::types::RaftFenceToken,
    pub(super) lease_ticks: u64,
    pub(super) now_tick: u64,
}

impl ExclusiveLeaseKind {
    const fn key_field(self) -> &'static str {
        match self {
            Self::Lock => "lock.key",
            Self::Election => "election.group",
        }
    }

    const fn acquire_holder_field(self) -> &'static str {
        match self {
            Self::Lock => "lock.owner",
            Self::Election => "election.candidate",
        }
    }

    const fn holder_field(self) -> &'static str {
        match self {
            Self::Lock => "lock.owner",
            Self::Election => "election.leader",
        }
    }

    const fn lease_ticks_field(self) -> &'static str {
        match self {
            Self::Lock => "lock.lease_ticks",
            Self::Election => "election.lease_ticks",
        }
    }

    const fn capacity_label(self) -> &'static str {
        match self {
            Self::Lock => "locks",
            Self::Election => "elections",
        }
    }

    fn resource_key(self, key: &str) -> String {
        match self {
            Self::Lock => lock_resource_key(key),
            Self::Election => election_resource_key(key),
        }
    }

    fn held_by_other(
        self,
        key: String,
        holder: String,
        lease_expires_tick: u64,
    ) -> super::error::ReplicatedCoordinationError {
        match self {
            Self::Lock => super::error::ReplicatedCoordinationError::LockHeldByOther {
                key,
                holder,
                lease_expires_tick,
            },
            Self::Election => super::error::ReplicatedCoordinationError::LeaderHeldByOther {
                group: key,
                leader: holder,
                lease_expires_tick,
            },
        }
    }

    fn not_held(self, key: String) -> super::error::ReplicatedCoordinationError {
        match self {
            Self::Lock => super::error::ReplicatedCoordinationError::LockNotHeld(key),
            Self::Election => super::error::ReplicatedCoordinationError::LeaderNotHeld(key),
        }
    }

    fn granted(
        self,
        key: String,
        holder: String,
        fence: super::types::RaftFenceToken,
        lease_expires_tick: u64,
    ) -> super::types::ReplicatedCoordinationOutcome {
        match self {
            Self::Lock => super::types::ReplicatedCoordinationOutcome::LockGranted {
                key,
                owner: holder,
                fence,
                lease_expires_tick,
            },
            Self::Election => super::types::ReplicatedCoordinationOutcome::LeaderElected {
                group: key,
                leader: holder,
                fence,
                lease_expires_tick,
            },
        }
    }

    fn released(
        self,
        key: String,
        holder: String,
        fence: super::types::RaftFenceToken,
    ) -> super::types::ReplicatedCoordinationOutcome {
        match self {
            Self::Lock => super::types::ReplicatedCoordinationOutcome::LockReleased {
                key,
                owner: holder,
                fence,
            },
            Self::Election => super::types::ReplicatedCoordinationOutcome::LeaderSteppedDown {
                group: key,
                leader: holder,
                fence,
            },
        }
    }
}

impl super::ReplicatedCoordinationState {
    fn lease_entry(&self, kind: ExclusiveLeaseKind, key: &str) -> Option<(&str, super::types::RaftFenceToken, u64)> {
        match kind {
            ExclusiveLeaseKind::Lock => {
                self.locks.get(key).map(|entry| (entry.owner.as_str(), entry.fence, entry.lease_expires_tick))
            }
            ExclusiveLeaseKind::Election => {
                self.elections.get(key).map(|entry| (entry.leader.as_str(), entry.fence, entry.lease_expires_tick))
            }
        }
    }

    fn live_other_lease_count(&self, kind: ExclusiveLeaseKind, key: &str, now_tick: u64) -> usize {
        match kind {
            ExclusiveLeaseKind::Lock => self
                .locks
                .iter()
                .filter(|(existing_key, entry)| existing_key.as_str() != key && entry.lease_expires_tick > now_tick)
                .count(),
            ExclusiveLeaseKind::Election => self
                .elections
                .iter()
                .filter(|(existing_key, entry)| existing_key.as_str() != key && entry.lease_expires_tick > now_tick)
                .count(),
        }
    }

    fn validate_active_lease(&self, check: &ActiveCheck<'_>) -> Result<(), super::error::ReplicatedCoordinationError> {
        let Some((existing_holder, existing_fence, lease_expires_tick)) = self.lease_entry(check.kind, check.key)
        else {
            return Err(check.kind.not_held(check.key.to_owned()));
        };
        if lease_expires_tick <= check.cutoff_tick {
            return Err(check.kind.not_held(check.key.to_owned()));
        }
        if existing_fence != check.fence {
            return Err(super::error::ReplicatedCoordinationError::StaleFenceToken {
                resource: check.resource.to_owned(),
                expected: existing_fence,
                presented: check.fence,
            });
        }
        if existing_holder != check.holder {
            return Err(super::error::ReplicatedCoordinationError::OwnerMismatch {
                expected: existing_holder.to_owned(),
                presented: check.holder.to_owned(),
            });
        }
        Ok(())
    }

    pub(super) fn apply_acquire_exclusive_lease(
        &mut self,
        kind: ExclusiveLeaseKind,
        params: ExclusiveLeaseAcquire,
    ) -> Result<super::types::ReplicatedCoordinationOutcome, super::error::ReplicatedCoordinationError> {
        let ExclusiveLeaseAcquire {
            log_index,
            term,
            key,
            holder,
            lease_ticks,
            now_tick,
        } = params;
        super::fencing::require_non_empty(&key, kind.key_field())?;
        super::fencing::require_non_empty(&holder, kind.acquire_holder_field())?;
        if lease_ticks == 0 {
            return Err(super::error::ReplicatedCoordinationError::InvalidField(kind.lease_ticks_field()));
        }
        self.check_tick_monotonic(now_tick)?;
        let lease_expires_tick = now_tick
            .checked_add(lease_ticks)
            .ok_or(super::error::ReplicatedCoordinationError::InvalidField(kind.lease_ticks_field()))?;

        if let Some((existing_holder, _, existing_expiry)) = self.lease_entry(kind, &key)
            && existing_expiry > now_tick
        {
            return Err(kind.held_by_other(key, existing_holder.to_owned(), existing_expiry));
        }
        if self.live_other_lease_count(kind, &key, now_tick) >= super::MAX_REPLICATED_RESOURCES {
            return Err(super::error::ReplicatedCoordinationError::CapacityExceeded(kind.capacity_label()));
        }
        let next_seq = self.next_fence_sequence.max(1);
        next_seq.checked_add(1).ok_or(super::error::ReplicatedCoordinationError::SequenceOverflow)?;

        self.logical_tick = now_tick;
        self.reap_expired(now_tick);

        let resource = kind.resource_key(&key);
        let fence = self.mint_fence(&resource, log_index, term)?;
        match kind {
            ExclusiveLeaseKind::Lock => {
                self.locks.insert(key.clone(), super::types::ReplicatedLockEntry {
                    owner: holder.clone(),
                    fence,
                    lease_expires_tick,
                });
            }
            ExclusiveLeaseKind::Election => {
                self.elections.insert(key.clone(), super::types::ReplicatedLeaderEntry {
                    leader: holder.clone(),
                    fence,
                    lease_expires_tick,
                });
            }
        }
        Ok(kind.granted(key, holder, fence, lease_expires_tick))
    }

    pub(super) fn apply_renew_exclusive_lease(
        &mut self,
        kind: ExclusiveLeaseKind,
        params: ExclusiveLeaseRenew,
    ) -> Result<super::types::ReplicatedCoordinationOutcome, super::error::ReplicatedCoordinationError> {
        let ExclusiveLeaseRenew {
            key,
            holder,
            fence,
            lease_ticks,
            now_tick,
        } = params;
        super::fencing::require_non_empty(&key, kind.key_field())?;
        super::fencing::require_non_empty(&holder, kind.holder_field())?;
        if lease_ticks == 0 {
            return Err(super::error::ReplicatedCoordinationError::InvalidField(kind.lease_ticks_field()));
        }
        self.check_tick_monotonic(now_tick)?;
        let lease_expires_tick = now_tick
            .checked_add(lease_ticks)
            .ok_or(super::error::ReplicatedCoordinationError::InvalidField(kind.lease_ticks_field()))?;

        let resource = kind.resource_key(&key);
        self.check_exact_hwm(&resource, fence)?;
        self.validate_active_lease(&ActiveCheck {
            kind,
            key: &key,
            holder: &holder,
            fence,
            cutoff_tick: now_tick,
            resource: &resource,
        })?;

        self.logical_tick = now_tick;
        self.reap_expired(now_tick);
        match kind {
            ExclusiveLeaseKind::Lock => {
                if let Some(live) = self.locks.get_mut(&key) {
                    live.lease_expires_tick = lease_expires_tick;
                }
            }
            ExclusiveLeaseKind::Election => {
                if let Some(live) = self.elections.get_mut(&key) {
                    live.lease_expires_tick = lease_expires_tick;
                }
            }
        }
        Ok(kind.granted(key, holder, fence, lease_expires_tick))
    }

    pub(super) fn apply_release_exclusive_lease(
        &mut self,
        kind: ExclusiveLeaseKind,
        key: String,
        holder: String,
        fence: super::types::RaftFenceToken,
    ) -> Result<super::types::ReplicatedCoordinationOutcome, super::error::ReplicatedCoordinationError> {
        super::fencing::require_non_empty(&key, kind.key_field())?;
        super::fencing::require_non_empty(&holder, kind.holder_field())?;
        let resource = kind.resource_key(&key);
        self.check_exact_hwm(&resource, fence)?;
        self.validate_active_lease(&ActiveCheck {
            kind,
            key: &key,
            holder: &holder,
            fence,
            cutoff_tick: self.logical_tick,
            resource: &resource,
        })?;

        match kind {
            ExclusiveLeaseKind::Lock => {
                self.locks.remove(&key);
            }
            ExclusiveLeaseKind::Election => {
                self.elections.remove(&key);
            }
        }
        Ok(kind.released(key, holder, fence))
    }
}

struct ActiveCheck<'a> {
    kind: ExclusiveLeaseKind,
    key: &'a str,
    holder: &'a str,
    fence: super::types::RaftFenceToken,
    cutoff_tick: u64,
    resource: &'a str,
}
