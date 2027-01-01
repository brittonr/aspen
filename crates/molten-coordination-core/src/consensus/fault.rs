//! Typed errors for the deterministic Raft-replicated coordination state machine.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// Typed errors returned by [`super::ReplicatedCoordinationState`].
#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum ReplicatedCoordinationError {
    NonMonotonicLogIndex {
        last_applied_index: u64,
        presented_index: u64,
    },
    TermRegression {
        last_applied_term: u64,
        presented_term: u64,
    },
    TickRegression {
        current_tick: u64,
        presented_tick: u64,
    },
    InvalidField(&'static str),
    LockHeldByOther {
        key: String,
        holder: String,
        lease_expires_tick: u64,
    },
    LockNotHeld(String),
    LeaderHeldByOther {
        group: String,
        leader: String,
        lease_expires_tick: u64,
    },
    LeaderNotHeld(String),
    OwnerMismatch {
        expected: String,
        presented: String,
    },
    StaleFenceToken {
        resource: String,
        expected: super::types::RaftFenceToken,
        presented: super::types::RaftFenceToken,
    },
    SemaphoreNotFound(String),
    InsufficientPermits {
        key: String,
        requested: u64,
        available: u64,
    },
    SemaphoreGrantNotFound {
        key: String,
        holder: String,
    },
    CompareAndSwapMismatch {
        key: String,
        expected: i64,
        actual: i64,
    },
    CounterOverflow(String),
    SequenceOverflow,
    CapacityExceeded(&'static str),
    SnapshotDecode(String),
}

impl core::fmt::Display for ReplicatedCoordinationError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::NonMonotonicLogIndex {
                last_applied_index,
                presented_index,
            } => write!(
                formatter,
                "Raft log index {presented_index} must strictly exceed last_applied_index {last_applied_index}"
            ),
            Self::TermRegression {
                last_applied_term,
                presented_term,
            } => write!(formatter, "Raft term {presented_term} regressed below last_applied_term {last_applied_term}"),
            Self::TickRegression {
                current_tick,
                presented_tick,
            } => write!(formatter, "logical fabric tick {presented_tick} regressed below current tick {current_tick}"),
            Self::InvalidField(field) => write!(formatter, "invalid replicated coordination field `{field}`"),
            Self::LockHeldByOther {
                key,
                holder,
                lease_expires_tick,
            } => write!(formatter, "lock `{key}` is held by `{holder}` until tick {lease_expires_tick}"),
            Self::LockNotHeld(key) => write!(formatter, "lock `{key}` is not currently held"),
            Self::LeaderHeldByOther {
                group,
                leader,
                lease_expires_tick,
            } => write!(formatter, "leader election `{group}` is held by `{leader}` until tick {lease_expires_tick}"),
            Self::LeaderNotHeld(group) => write!(formatter, "leader election `{group}` has no active leader"),
            Self::OwnerMismatch { expected, presented } => {
                write!(formatter, "owner mismatch: expected `{expected}`, got `{presented}`")
            }
            Self::StaleFenceToken {
                resource,
                expected,
                presented,
            } => write!(
                formatter,
                "stale fence token for `{resource}`: presented {presented:?}, required >= {expected:?}"
            ),
            Self::SemaphoreNotFound(key) => write!(formatter, "semaphore `{key}` does not exist"),
            Self::InsufficientPermits {
                key,
                requested,
                available,
            } => write!(formatter, "semaphore `{key}` has only {available} available permits, requested {requested}"),
            Self::SemaphoreGrantNotFound { key, holder } => {
                write!(formatter, "semaphore `{key}` has no active grant for `{holder}`")
            }
            Self::CompareAndSwapMismatch { key, expected, actual } => {
                write!(formatter, "counter `{key}` CAS mismatch: expected {expected}, actual {actual}")
            }
            Self::CounterOverflow(key) => write!(formatter, "counter `{key}` integer overflow"),
            Self::SequenceOverflow => formatter.write_str("replicated coordination fence sequence overflow"),
            Self::CapacityExceeded(label) => write!(formatter, "replicated coordination bound exceeded for {label}"),
            Self::SnapshotDecode(detail) => {
                write!(formatter, "replicated coordination snapshot decode error: {detail}")
            }
        }
    }
}

impl core::error::Error for ReplicatedCoordinationError {}
