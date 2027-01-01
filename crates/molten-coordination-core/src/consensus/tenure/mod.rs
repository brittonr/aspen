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
#[octet::sealed_enum]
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
    ) -> super::fault::ReplicatedCoordinationError {
        match self {
            Self::Lock => super::fault::ReplicatedCoordinationError::LockHeldByOther {
                key,
                holder,
                lease_expires_tick,
            },
            Self::Election => super::fault::ReplicatedCoordinationError::LeaderHeldByOther {
                group: key,
                leader: holder,
                lease_expires_tick,
            },
        }
    }

    fn not_held(self, key: String) -> super::fault::ReplicatedCoordinationError {
        match self {
            Self::Lock => super::fault::ReplicatedCoordinationError::LockNotHeld(key),
            Self::Election => super::fault::ReplicatedCoordinationError::LeaderNotHeld(key),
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

mod ops;
