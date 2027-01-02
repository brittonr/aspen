//! Core data types, commands, and outcomes for the replicated coordination state machine.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// Committed Raft log coordinates `(log_index, term)` for one replicated command.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct LogEntryPosition {
    pub log_index: u64,
    pub term: u64,
}

/// Semaphore key and holder identity for canonical semaphore fencing resource keys.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SemaphoreHolder<'a> {
    pub key: &'a str,
    pub holder: &'a str,
}

/// Strictly monotonic fencing token bound to a committed Raft log entry `(term, log_index)` and
/// monotonic state-machine grant `sequence`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RaftFenceToken {
    pub term: u64,
    pub log_index: u64,
    pub sequence: u64,
}

impl RaftFenceToken {
    pub const ZERO: Self = Self {
        term: 0,
        log_index: 0,
        sequence: 0,
    };
}

/// Deterministic command committed through Raft and applied via
/// [`super::ReplicatedControlState::apply_committed`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReplicatedControlCommand {
    /// Acquire a distributed mutex lock with an explicit logical lease TTL.
    AcquireLock {
        key: String,
        owner: String,
        lease_ticks: u64,
        now_tick: u64,
    },
    /// Renew an active distributed mutex lock; requires matching current fencing token.
    RenewLock {
        key: String,
        owner: String,
        fence: RaftFenceToken,
        lease_ticks: u64,
        now_tick: u64,
    },
    /// Release an active distributed mutex lock; requires matching current fencing token.
    ReleaseLock {
        key: String,
        owner: String,
        fence: RaftFenceToken,
    },
    /// Advance logical fabric time and deterministically expire all elapsed leases across locks,
    /// semaphores, and leader elections.
    ExpireTick { now_tick: u64 },
    /// Create or update permit ceiling of a distributed semaphore.
    CreateSemaphore { key: String, max_permits: u64 },
    /// Acquire `permits` on a semaphore with an explicit logical lease TTL.
    AcquireSemaphore {
        key: String,
        holder: String,
        permits: u64,
        lease_ticks: u64,
        now_tick: u64,
    },
    /// Release a semaphore grant; requires matching current fencing token.
    ReleaseSemaphore {
        key: String,
        holder: String,
        fence: RaftFenceToken,
    },
    /// Add `delta` to a replicated signed counter, optionally fenced by `required_fence` against
    /// a named lock/election resource (`fence_resource`).
    CounterAdd {
        key: String,
        delta: i64,
        fence_resource: Option<(String, RaftFenceToken)>,
    },
    /// Atomic compare-and-swap on a replicated signed counter.
    CounterCompareAndSwap { key: String, expected: i64, next: i64 },
    /// Campaign to become the fenced leader for `group` with an explicit logical lease TTL.
    CampaignLeader {
        group: String,
        candidate: String,
        lease_ticks: u64,
        now_tick: u64,
    },
    /// Renew leadership lease for `group`; requires matching active fencing token.
    RenewLeader {
        group: String,
        leader: String,
        fence: RaftFenceToken,
        lease_ticks: u64,
        now_tick: u64,
    },
    /// Voluntarily step down as leader for `group`; requires matching active fencing token.
    StepDownLeader {
        group: String,
        leader: String,
        fence: RaftFenceToken,
    },
}

/// Active distributed mutex lock state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplicatedLockEntry {
    pub owner: String,
    pub fence: RaftFenceToken,
    pub lease_expires_tick: u64,
}

/// Active semaphore permit grant bound to a monotonic fencing token and logical lease.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplicatedSemaphoreGrant {
    pub permits: u64,
    pub fence: RaftFenceToken,
    pub lease_expires_tick: u64,
}

/// Replicated distributed semaphore state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplicatedSemaphoreState {
    pub max_permits: u64,
    pub holders: alloc::collections::BTreeMap<String, ReplicatedSemaphoreGrant>,
}

impl ReplicatedSemaphoreState {
    pub fn in_use(&self) -> u64 {
        self.holders.values().fold(0u64, |acc, grant| acc.saturating_add(grant.permits))
    }

    pub fn in_use_at(&self, now_tick: u64) -> u64 {
        self.holders
            .values()
            .filter(|grant| grant.lease_expires_tick > now_tick)
            .fold(0u64, |acc, grant| acc.saturating_add(grant.permits))
    }

    pub fn available(&self) -> u64 {
        self.max_permits.saturating_sub(self.in_use())
    }

    pub fn available_at(&self, now_tick: u64) -> u64 {
        self.max_permits.saturating_sub(self.in_use_at(now_tick))
    }
}

/// Active leader-election state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplicatedLeaderEntry {
    pub leader: String,
    pub fence: RaftFenceToken,
    pub lease_expires_tick: u64,
}

/// Deterministic summary of expired leases reaped at a logical fabric tick.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ExpiredLeasesSummary {
    pub now_tick: u64,
    pub expired_locks: Vec<String>,
    pub expired_semaphore_holders: Vec<(String, String)>,
    pub expired_elections: Vec<String>,
}

impl ExpiredLeasesSummary {
    pub fn total_expired(&self) -> u64 {
        const fn usize_to_u64(value: usize) -> u64 {
            const { assert!(usize::BITS <= u64::BITS) };
            value as u64
        }
        let locks = usize_to_u64(self.expired_locks.len());
        let holders = usize_to_u64(self.expired_semaphore_holders.len());
        let elections = usize_to_u64(self.expired_elections.len());
        locks.saturating_add(holders).saturating_add(elections)
    }
}

/// Deterministic outcome returned by [`super::ReplicatedControlState::apply_committed`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReplicatedControlOutcome {
    LockGranted {
        key: String,
        owner: String,
        fence: RaftFenceToken,
        lease_expires_tick: u64,
    },
    LockReleased {
        key: String,
        owner: String,
        fence: RaftFenceToken,
    },
    TickExpired(ExpiredLeasesSummary),
    SemaphoreConfigured {
        key: String,
        max_permits: u64,
    },
    SemaphoreGranted {
        key: String,
        holder: String,
        permits: u64,
        fence: RaftFenceToken,
        lease_expires_tick: u64,
    },
    SemaphoreReleased {
        key: String,
        holder: String,
        fence: RaftFenceToken,
    },
    CounterUpdated {
        key: String,
        value: i64,
    },
    LeaderElected {
        group: String,
        leader: String,
        fence: RaftFenceToken,
        lease_expires_tick: u64,
    },
    LeaderSteppedDown {
        group: String,
        leader: String,
        fence: RaftFenceToken,
    },
}

pub(super) struct SemaphoreAcquireParams {
    pub(super) log_index: u64,
    pub(super) term: u64,
    pub(super) key: String,
    pub(super) holder: String,
    pub(super) permits: u64,
    pub(super) lease_ticks: u64,
    pub(super) now_tick: u64,
}
