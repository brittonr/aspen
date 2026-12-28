//! Deterministic Raft-replicated coordination state machine (`#![no_std]` + `alloc`).
//!
//! Applies committed Raft log entries `(log_index, term, ReplicatedCoordinationCommand)` to
//! distributed mutex locks with monotonic fencing tokens, TTL leases expired strictly by explicit
//! logical fabric tick (zero wall-clock nondeterminism), semaphores, atomic counters, and leader
//! elections, with canonical Preserves snapshot/restore roundtrip.

use alloc::collections::BTreeMap;

use molten_preserves_core::build::canonical_hash;
use molten_preserves_core::build::record;
use molten_preserves_core::build::sequence;
use molten_preserves_core::build::string;
use molten_preserves_core::build::u64_value;
use molten_preserves_core::model::PackedValue;
use molten_preserves_core::reader::DecodeLimits;
use molten_preserves_core::reader::decode_canonical;
use molten_preserves_core::writer::encode_canonical;

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

pub const REPLICATED_COORDINATION_SNAPSHOT_SCHEMA: &str = "aspen.replicated-coordination.snapshot.v1";
const REPLICATED_SNAPSHOT_RECORD_LABEL: &str = "replicated-coordination-snapshot-v1";
const MAX_REPLICATED_RESOURCES: usize = 4_096;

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

    pub fn to_packed_value(self) -> PackedValue {
        record("raft-fence-token-v1", vec![
            u64_value(self.term),
            u64_value(self.log_index),
            u64_value(self.sequence),
        ])
    }

    pub fn from_packed_value(value: &PackedValue) -> Result<Self, ReplicatedCoordinationError> {
        let fields = value
            .symbol_record_fields("raft-fence-token-v1", 3)
            .ok_or_else(|| ReplicatedCoordinationError::SnapshotDecode("expected <raft-fence-token-v1 ...>".into()))?;
        Ok(Self {
            term: read_u64(&fields[0], "fence.term")?,
            log_index: read_u64(&fields[1], "fence.log_index")?,
            sequence: read_u64(&fields[2], "fence.sequence")?,
        })
    }
}

/// Deterministic command committed through Raft and applied via
/// [`ReplicatedCoordinationState::apply_committed`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReplicatedCoordinationCommand {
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
    /// Create or update capacity of a distributed semaphore.
    CreateSemaphore { key: String, capacity: u64 },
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
    pub capacity: u64,
    pub holders: BTreeMap<String, ReplicatedSemaphoreGrant>,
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
        self.capacity.saturating_sub(self.in_use())
    }

    pub fn available_at(&self, now_tick: u64) -> u64 {
        self.capacity.saturating_sub(self.in_use_at(now_tick))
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
        let locks = u64::try_from(self.expired_locks.len()).unwrap_or(u64::MAX);
        let holders = u64::try_from(self.expired_semaphore_holders.len()).unwrap_or(u64::MAX);
        let elections = u64::try_from(self.expired_elections.len()).unwrap_or(u64::MAX);
        locks.saturating_add(holders).saturating_add(elections)
    }
}

/// Deterministic outcome returned by [`ReplicatedCoordinationState::apply_committed`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReplicatedCoordinationOutcome {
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
        capacity: u64,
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

/// Typed errors returned by [`ReplicatedCoordinationState`].
#[derive(Debug, Clone, PartialEq, Eq)]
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
        expected: RaftFenceToken,
        presented: RaftFenceToken,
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

/// Pure deterministic Raft-replicated coordination state machine.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ReplicatedCoordinationState {
    pub last_applied_index: u64,
    pub last_applied_term: u64,
    pub next_fence_sequence: u64,
    pub logical_tick: u64,
    pub locks: BTreeMap<String, ReplicatedLockEntry>,
    pub semaphores: BTreeMap<String, ReplicatedSemaphoreState>,
    pub counters: BTreeMap<String, i64>,
    pub elections: BTreeMap<String, ReplicatedLeaderEntry>,
    /// Monotonic high-water fencing token per resource (`lock:<k>`, `election:<g>`, `sem:<k>:<h>`),
    /// ensuring stale tokens are rejected even after release or lease expiry.
    pub highest_fence_by_resource: BTreeMap<String, RaftFenceToken>,
}

impl ReplicatedCoordinationState {
    pub fn new() -> Self {
        Self {
            next_fence_sequence: 1,
            ..Self::default()
        }
    }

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

    fn check_exact_hwm(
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

    fn check_tick_monotonic(&self, now_tick: u64) -> Result<(), ReplicatedCoordinationError> {
        if now_tick < self.logical_tick {
            return Err(ReplicatedCoordinationError::TickRegression {
                current_tick: self.logical_tick,
                presented_tick: now_tick,
            });
        }
        Ok(())
    }

    /// Deterministically apply one committed Raft log entry `(log_index, term, cmd)`.
    ///
    /// Never reads wall-clock time; all lease expirations derive solely from explicit `now_tick`
    /// values carried in committed commands.
    pub fn apply_committed(
        &mut self,
        log_index: u64,
        term: u64,
        cmd: ReplicatedCoordinationCommand,
    ) -> Result<ReplicatedCoordinationOutcome, ReplicatedCoordinationError> {
        if log_index == 0 || log_index <= self.last_applied_index {
            return Err(ReplicatedCoordinationError::NonMonotonicLogIndex {
                last_applied_index: self.last_applied_index,
                presented_index: log_index,
            });
        }
        if term < self.last_applied_term {
            return Err(ReplicatedCoordinationError::TermRegression {
                last_applied_term: self.last_applied_term,
                presented_term: term,
            });
        }

        let outcome = match cmd {
            ReplicatedCoordinationCommand::AcquireLock {
                key,
                owner,
                lease_ticks,
                now_tick,
            } => self.apply_acquire_lock(log_index, term, key, owner, lease_ticks, now_tick)?,
            ReplicatedCoordinationCommand::RenewLock {
                key,
                owner,
                fence,
                lease_ticks,
                now_tick,
            } => self.apply_renew_lock(key, owner, fence, lease_ticks, now_tick)?,
            ReplicatedCoordinationCommand::ReleaseLock { key, owner, fence } => {
                self.apply_release_lock(key, owner, fence)?
            }
            ReplicatedCoordinationCommand::ExpireTick { now_tick } => {
                self.advance_tick(now_tick)?;
                ReplicatedCoordinationOutcome::TickExpired(self.reap_expired(now_tick))
            }
            ReplicatedCoordinationCommand::CreateSemaphore { key, capacity } => {
                self.apply_create_semaphore(key, capacity)?
            }
            ReplicatedCoordinationCommand::AcquireSemaphore {
                key,
                holder,
                permits,
                lease_ticks,
                now_tick,
            } => self.apply_acquire_semaphore(SemaphoreAcquireParams {
                log_index,
                term,
                key,
                holder,
                permits,
                lease_ticks,
                now_tick,
            })?,
            ReplicatedCoordinationCommand::ReleaseSemaphore { key, holder, fence } => {
                self.apply_release_semaphore(key, holder, fence)?
            }
            ReplicatedCoordinationCommand::CounterAdd {
                key,
                delta,
                fence_resource,
            } => self.apply_counter_add(key, delta, fence_resource)?,
            ReplicatedCoordinationCommand::CounterCompareAndSwap { key, expected, next } => {
                self.apply_counter_cas(key, expected, next)?
            }
            ReplicatedCoordinationCommand::CampaignLeader {
                group,
                candidate,
                lease_ticks,
                now_tick,
            } => self.apply_campaign_leader(log_index, term, group, candidate, lease_ticks, now_tick)?,
            ReplicatedCoordinationCommand::RenewLeader {
                group,
                leader,
                fence,
                lease_ticks,
                now_tick,
            } => self.apply_renew_leader(group, leader, fence, lease_ticks, now_tick)?,
            ReplicatedCoordinationCommand::StepDownLeader { group, leader, fence } => {
                self.apply_step_down_leader(group, leader, fence)?
            }
        };

        self.last_applied_index = log_index;
        self.last_applied_term = term;
        Ok(outcome)
    }

    /// Encode this state into a canonical deterministic [`PackedValue`] snapshot.
    pub fn to_packed_value(&self) -> PackedValue {
        let locks = self
            .locks
            .iter()
            .map(|(key, entry)| {
                record("lock-entry", vec![
                    string(key),
                    string(&entry.owner),
                    entry.fence.to_packed_value(),
                    u64_value(entry.lease_expires_tick),
                ])
            })
            .collect();

        let semaphores = self
            .semaphores
            .iter()
            .map(|(key, sem)| {
                let holders = sem
                    .holders
                    .iter()
                    .map(|(holder, grant)| {
                        record("sem-holder", vec![
                            string(holder),
                            u64_value(grant.permits),
                            grant.fence.to_packed_value(),
                            u64_value(grant.lease_expires_tick),
                        ])
                    })
                    .collect();
                record("semaphore-entry", vec![string(key), u64_value(sem.capacity), sequence(holders)])
            })
            .collect();

        let counters = self
            .counters
            .iter()
            .map(|(key, value)| record("counter-entry", vec![string(key), PackedValue::from(*value)]))
            .collect();

        let elections = self
            .elections
            .iter()
            .map(|(group, entry)| {
                record("election-entry", vec![
                    string(group),
                    string(&entry.leader),
                    entry.fence.to_packed_value(),
                    u64_value(entry.lease_expires_tick),
                ])
            })
            .collect();

        let fences = self
            .highest_fence_by_resource
            .iter()
            .map(|(resource, fence)| record("fence-hwm", vec![string(resource), fence.to_packed_value()]))
            .collect();

        record(REPLICATED_SNAPSHOT_RECORD_LABEL, vec![
            string(REPLICATED_COORDINATION_SNAPSHOT_SCHEMA),
            u64_value(self.last_applied_index),
            u64_value(self.last_applied_term),
            u64_value(self.next_fence_sequence),
            u64_value(self.logical_tick),
            sequence(locks),
            sequence(semaphores),
            sequence(counters),
            sequence(elections),
            sequence(fences),
        ])
    }

    /// Encode this state into canonical packed Preserves bytes for Raft snapshot persistence.
    pub fn encode_canonical(&self) -> Vec<u8> {
        encode_canonical(&self.to_packed_value())
    }

    /// Content-addressed BLAKE3 digest of this state's canonical snapshot.
    pub fn state_hash(&self) -> String {
        canonical_hash(&self.to_packed_value())
    }

    /// Strictly decode canonical snapshot bytes back into an identical
    /// [`ReplicatedCoordinationState`].
    pub fn decode_canonical(bytes: &[u8]) -> Result<Self, ReplicatedCoordinationError> {
        let value = decode_canonical(bytes, &DecodeLimits::IN_MEMORY)
            .map_err(|err| ReplicatedCoordinationError::SnapshotDecode(format!("{err}")))?;
        Self::from_packed_value(&value)
    }

    /// Strictly decode a [`PackedValue`] snapshot into a [`ReplicatedCoordinationState`].
    pub fn from_packed_value(value: &PackedValue) -> Result<Self, ReplicatedCoordinationError> {
        let fields = value.symbol_record_fields(REPLICATED_SNAPSHOT_RECORD_LABEL, 10).ok_or_else(|| {
            ReplicatedCoordinationError::SnapshotDecode(format!("expected <{REPLICATED_SNAPSHOT_RECORD_LABEL} ...>"))
        })?;
        let schema = read_str(&fields[0], "schema")?;
        if schema != REPLICATED_COORDINATION_SNAPSHOT_SCHEMA {
            return Err(ReplicatedCoordinationError::SnapshotDecode(format!("unsupported snapshot schema `{schema}`")));
        }

        let last_applied_index = read_u64(&fields[1], "last_applied_index")?;
        let last_applied_term = read_u64(&fields[2], "last_applied_term")?;
        let next_fence_sequence = read_u64(&fields[3], "next_fence_sequence")?;
        let logical_tick = read_u64(&fields[4], "logical_tick")?;

        let locks = decode_locks(&fields[5])?;
        let semaphores = decode_semaphores(&fields[6])?;
        let counters = decode_counters(&fields[7])?;
        let elections = decode_elections(&fields[8])?;
        let highest_fence_by_resource = decode_fence_hwm(&fields[9])?;

        Ok(Self {
            last_applied_index,
            last_applied_term,
            next_fence_sequence,
            logical_tick,
            locks,
            semaphores,
            counters,
            elections,
            highest_fence_by_resource,
        })
    }

    fn advance_tick(&mut self, now_tick: u64) -> Result<(), ReplicatedCoordinationError> {
        if now_tick < self.logical_tick {
            return Err(ReplicatedCoordinationError::TickRegression {
                current_tick: self.logical_tick,
                presented_tick: now_tick,
            });
        }
        self.logical_tick = now_tick;
        Ok(())
    }

    fn mint_fence(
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

    fn reap_expired(&mut self, now_tick: u64) -> ExpiredLeasesSummary {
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

    fn apply_acquire_lock(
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

    fn apply_renew_lock(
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

    fn apply_release_lock(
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

    fn apply_create_semaphore(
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

    fn apply_acquire_semaphore(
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

    fn apply_release_semaphore(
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

    fn apply_counter_add(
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

    fn apply_counter_cas(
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

    fn apply_campaign_leader(
        &mut self,
        log_index: u64,
        term: u64,
        group: String,
        candidate: String,
        lease_ticks: u64,
        now_tick: u64,
    ) -> Result<ReplicatedCoordinationOutcome, ReplicatedCoordinationError> {
        require_non_empty(&group, "election.group")?;
        require_non_empty(&candidate, "election.candidate")?;
        if lease_ticks == 0 {
            return Err(ReplicatedCoordinationError::InvalidField("election.lease_ticks"));
        }
        self.check_tick_monotonic(now_tick)?;
        let lease_expires_tick = now_tick
            .checked_add(lease_ticks)
            .ok_or(ReplicatedCoordinationError::InvalidField("election.lease_ticks"))?;

        if let Some(existing) = self.elections.get(&group)
            && existing.lease_expires_tick > now_tick
        {
            return Err(ReplicatedCoordinationError::LeaderHeldByOther {
                group,
                leader: existing.leader.clone(),
                lease_expires_tick: existing.lease_expires_tick,
            });
        }
        let live_elections = self
            .elections
            .iter()
            .filter(|(g, entry)| g.as_str() != group.as_str() && entry.lease_expires_tick > now_tick)
            .count();
        if live_elections >= MAX_REPLICATED_RESOURCES {
            return Err(ReplicatedCoordinationError::CapacityExceeded("elections"));
        }
        let next_seq = self.next_fence_sequence.max(1);
        next_seq.checked_add(1).ok_or(ReplicatedCoordinationError::SequenceOverflow)?;

        self.logical_tick = now_tick;
        self.reap_expired(now_tick);

        let resource = election_resource_key(&group);
        let fence = self.mint_fence(&resource, log_index, term)?;
        self.elections.insert(group.clone(), ReplicatedLeaderEntry {
            leader: candidate.clone(),
            fence,
            lease_expires_tick,
        });
        Ok(ReplicatedCoordinationOutcome::LeaderElected {
            group,
            leader: candidate,
            fence,
            lease_expires_tick,
        })
    }

    fn apply_renew_leader(
        &mut self,
        group: String,
        leader: String,
        fence: RaftFenceToken,
        lease_ticks: u64,
        now_tick: u64,
    ) -> Result<ReplicatedCoordinationOutcome, ReplicatedCoordinationError> {
        require_non_empty(&group, "election.group")?;
        require_non_empty(&leader, "election.leader")?;
        if lease_ticks == 0 {
            return Err(ReplicatedCoordinationError::InvalidField("election.lease_ticks"));
        }
        self.check_tick_monotonic(now_tick)?;
        let lease_expires_tick = now_tick
            .checked_add(lease_ticks)
            .ok_or(ReplicatedCoordinationError::InvalidField("election.lease_ticks"))?;

        let resource = election_resource_key(&group);
        self.check_exact_hwm(&resource, fence)?;

        let entry = self
            .elections
            .get(&group)
            .ok_or_else(|| ReplicatedCoordinationError::LeaderNotHeld(group.clone()))?;
        if entry.lease_expires_tick <= now_tick {
            return Err(ReplicatedCoordinationError::LeaderNotHeld(group));
        }
        if entry.fence != fence {
            return Err(ReplicatedCoordinationError::StaleFenceToken {
                resource,
                expected: entry.fence,
                presented: fence,
            });
        }
        if entry.leader != leader {
            return Err(ReplicatedCoordinationError::OwnerMismatch {
                expected: entry.leader.clone(),
                presented: leader,
            });
        }

        self.logical_tick = now_tick;
        self.reap_expired(now_tick);
        if let Some(live) = self.elections.get_mut(&group) {
            live.lease_expires_tick = lease_expires_tick;
        }
        Ok(ReplicatedCoordinationOutcome::LeaderElected {
            group,
            leader,
            fence,
            lease_expires_tick,
        })
    }

    fn apply_step_down_leader(
        &mut self,
        group: String,
        leader: String,
        fence: RaftFenceToken,
    ) -> Result<ReplicatedCoordinationOutcome, ReplicatedCoordinationError> {
        require_non_empty(&group, "election.group")?;
        require_non_empty(&leader, "election.leader")?;
        let resource = election_resource_key(&group);
        self.check_exact_hwm(&resource, fence)?;

        let existing = self
            .elections
            .get(&group)
            .ok_or_else(|| ReplicatedCoordinationError::LeaderNotHeld(group.clone()))?;
        if existing.lease_expires_tick <= self.logical_tick {
            return Err(ReplicatedCoordinationError::LeaderNotHeld(group));
        }
        if existing.fence != fence {
            return Err(ReplicatedCoordinationError::StaleFenceToken {
                resource,
                expected: existing.fence,
                presented: fence,
            });
        }
        if existing.leader != leader {
            return Err(ReplicatedCoordinationError::OwnerMismatch {
                expected: existing.leader.clone(),
                presented: leader,
            });
        }
        self.elections.remove(&group);
        Ok(ReplicatedCoordinationOutcome::LeaderSteppedDown { group, leader, fence })
    }
}

struct SemaphoreAcquireParams {
    log_index: u64,
    term: u64,
    key: String,
    holder: String,
    permits: u64,
    lease_ticks: u64,
    now_tick: u64,
}

/// Canonical resource-key helper for lock fencing high-water marks.
pub fn lock_resource_key(key: &str) -> String {
    format!("lock:{key}")
}

/// Canonical resource-key helper for leader-election fencing high-water marks.
pub fn election_resource_key(group: &str) -> String {
    format!("election:{group}")
}

/// Canonical resource-key helper for semaphore-holder fencing high-water marks.
pub fn semaphore_resource_key(key: &str, holder: &str) -> String {
    format!("sem:{key}:{holder}")
}

fn require_non_empty(value: &str, field: &'static str) -> Result<(), ReplicatedCoordinationError> {
    if value.trim().is_empty() {
        return Err(ReplicatedCoordinationError::InvalidField(field));
    }
    Ok(())
}

fn read_str(value: &PackedValue, field: &str) -> Result<String, ReplicatedCoordinationError> {
    value
        .as_str()
        .map(str::to_owned)
        .ok_or_else(|| ReplicatedCoordinationError::SnapshotDecode(format!("expected string for {field}")))
}

fn read_u64(value: &PackedValue, field: &str) -> Result<u64, ReplicatedCoordinationError> {
    let PackedValue::SignedInteger(integer) = value else {
        return Err(ReplicatedCoordinationError::SnapshotDecode(format!("expected u64 for {field}")));
    };
    integer
        .to_u64()
        .ok_or_else(|| ReplicatedCoordinationError::SnapshotDecode(format!("u64 out of range for {field}")))
}

fn read_i64(value: &PackedValue, field: &str) -> Result<i64, ReplicatedCoordinationError> {
    let PackedValue::SignedInteger(integer) = value else {
        return Err(ReplicatedCoordinationError::SnapshotDecode(format!("expected i64 for {field}")));
    };
    integer
        .to_i128()
        .and_then(|val| i64::try_from(val).ok())
        .ok_or_else(|| ReplicatedCoordinationError::SnapshotDecode(format!("i64 out of range for {field}")))
}

fn read_seq<'a>(value: &'a PackedValue, field: &str) -> Result<&'a [PackedValue], ReplicatedCoordinationError> {
    match value {
        PackedValue::Sequence(items) => Ok(items.as_slice()),
        _ => Err(ReplicatedCoordinationError::SnapshotDecode(format!("expected sequence for {field}"))),
    }
}

fn decode_locks(value: &PackedValue) -> Result<BTreeMap<String, ReplicatedLockEntry>, ReplicatedCoordinationError> {
    read_seq(value, "locks")?
        .iter()
        .map(|item| {
            let fields = item
                .symbol_record_fields("lock-entry", 4)
                .ok_or_else(|| ReplicatedCoordinationError::SnapshotDecode("expected <lock-entry ...>".into()))?;
            let key = read_str(&fields[0], "lock.key")?;
            let owner = read_str(&fields[1], "lock.owner")?;
            let fence = RaftFenceToken::from_packed_value(&fields[2])?;
            let lease_expires_tick = read_u64(&fields[3], "lock.lease_expires_tick")?;
            Ok((key, ReplicatedLockEntry {
                owner,
                fence,
                lease_expires_tick,
            }))
        })
        .collect()
}

fn decode_semaphores(
    value: &PackedValue,
) -> Result<BTreeMap<String, ReplicatedSemaphoreState>, ReplicatedCoordinationError> {
    read_seq(value, "semaphores")?
        .iter()
        .map(|item| {
            let fields = item
                .symbol_record_fields("semaphore-entry", 3)
                .ok_or_else(|| ReplicatedCoordinationError::SnapshotDecode("expected <semaphore-entry ...>".into()))?;
            let key = read_str(&fields[0], "semaphore.key")?;
            let capacity = read_u64(&fields[1], "semaphore.capacity")?;
            let holders = read_seq(&fields[2], "semaphore.holders")?
                .iter()
                .map(|holder_val| {
                    let hfields = holder_val.symbol_record_fields("sem-holder", 4).ok_or_else(|| {
                        ReplicatedCoordinationError::SnapshotDecode("expected <sem-holder ...>".into())
                    })?;
                    let holder = read_str(&hfields[0], "sem_holder.id")?;
                    let permits = read_u64(&hfields[1], "sem_holder.permits")?;
                    let fence = RaftFenceToken::from_packed_value(&hfields[2])?;
                    let lease_expires_tick = read_u64(&hfields[3], "sem_holder.lease_expires_tick")?;
                    Ok((holder, ReplicatedSemaphoreGrant {
                        permits,
                        fence,
                        lease_expires_tick,
                    }))
                })
                .collect::<Result<BTreeMap<_, _>, ReplicatedCoordinationError>>()?;
            Ok((key, ReplicatedSemaphoreState { capacity, holders }))
        })
        .collect()
}

fn decode_counters(value: &PackedValue) -> Result<BTreeMap<String, i64>, ReplicatedCoordinationError> {
    read_seq(value, "counters")?
        .iter()
        .map(|item| {
            let fields = item
                .symbol_record_fields("counter-entry", 2)
                .ok_or_else(|| ReplicatedCoordinationError::SnapshotDecode("expected <counter-entry ...>".into()))?;
            let key = read_str(&fields[0], "counter.key")?;
            let val = read_i64(&fields[1], "counter.value")?;
            Ok((key, val))
        })
        .collect()
}

fn decode_elections(
    value: &PackedValue,
) -> Result<BTreeMap<String, ReplicatedLeaderEntry>, ReplicatedCoordinationError> {
    read_seq(value, "elections")?
        .iter()
        .map(|item| {
            let fields = item
                .symbol_record_fields("election-entry", 4)
                .ok_or_else(|| ReplicatedCoordinationError::SnapshotDecode("expected <election-entry ...>".into()))?;
            let group = read_str(&fields[0], "election.group")?;
            let leader = read_str(&fields[1], "election.leader")?;
            let fence = RaftFenceToken::from_packed_value(&fields[2])?;
            let lease_expires_tick = read_u64(&fields[3], "election.lease_expires_tick")?;
            Ok((group, ReplicatedLeaderEntry {
                leader,
                fence,
                lease_expires_tick,
            }))
        })
        .collect()
}

fn decode_fence_hwm(value: &PackedValue) -> Result<BTreeMap<String, RaftFenceToken>, ReplicatedCoordinationError> {
    read_seq(value, "highest_fence_by_resource")?
        .iter()
        .map(|item| {
            let fields = item
                .symbol_record_fields("fence-hwm", 2)
                .ok_or_else(|| ReplicatedCoordinationError::SnapshotDecode("expected <fence-hwm ...>".into()))?;
            let resource = read_str(&fields[0], "fence_hwm.resource")?;
            let fence = RaftFenceToken::from_packed_value(&fields[1])?;
            Ok((resource, fence))
        })
        .collect()
}
