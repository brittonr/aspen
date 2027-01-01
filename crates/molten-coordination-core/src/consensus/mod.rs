//! Deterministic Raft-replicated coordination state machine (`#![no_std]` + `alloc`).
//!
//! Applies committed Raft log entries `(log_index, term, ReplicatedCoordinationCommand)` to
//! distributed mutex locks with monotonic fencing tokens, TTL leases expired strictly by explicit
//! logical fabric tick (zero wall-clock nondeterminism), semaphores, atomic counters, and leader
//! elections, with canonical Preserves snapshot/restore roundtrip.

mod fault;
mod fencing;
mod semaphores;
mod snapshot;
mod tenure;
mod types;

pub use fault::ReplicatedCoordinationError;
pub use semaphores::semaphore_resource_key;
pub use snapshot::REPLICATED_COORDINATION_SNAPSHOT_SCHEMA;
pub use tenure::election_resource_key;
pub use tenure::lock_resource_key;
pub use types::ExpiredLeasesSummary;
pub use types::RaftFenceToken;
pub use types::ReplicatedCoordinationCommand;
pub use types::ReplicatedCoordinationOutcome;
pub use types::ReplicatedLeaderEntry;
pub use types::ReplicatedLockEntry;
pub use types::ReplicatedSemaphoreGrant;
pub use types::ReplicatedSemaphoreState;

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

const MAX_REPLICATED_RESOURCES: usize = 4_096;

/// Pure deterministic Raft-replicated coordination state machine.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ReplicatedCoordinationState {
    pub last_applied_index: u64,
    pub last_applied_term: u64,
    pub next_fence_sequence: u64,
    pub logical_tick: u64,
    pub locks: alloc::collections::BTreeMap<String, ReplicatedLockEntry>,
    pub semaphores: alloc::collections::BTreeMap<String, ReplicatedSemaphoreState>,
    pub counters: alloc::collections::BTreeMap<String, i64>,
    pub elections: alloc::collections::BTreeMap<String, ReplicatedLeaderEntry>,
    /// Monotonic high-water fencing token per resource (`lock:<k>`, `election:<g>`, `sem:<k>:<h>`),
    /// ensuring stale tokens are rejected even after release or lease expiry.
    pub highest_fence_by_resource: alloc::collections::BTreeMap<String, RaftFenceToken>,
}

impl ReplicatedCoordinationState {
    pub fn new() -> Self {
        Self {
            next_fence_sequence: 1,
            ..Self::default()
        }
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
            ReplicatedCoordinationCommand::AcquireLock { .. }
            | ReplicatedCoordinationCommand::RenewLock { .. }
            | ReplicatedCoordinationCommand::ReleaseLock { .. } => self.apply_lock_command(log_index, term, cmd)?,
            ReplicatedCoordinationCommand::CampaignLeader { .. }
            | ReplicatedCoordinationCommand::RenewLeader { .. }
            | ReplicatedCoordinationCommand::StepDownLeader { .. } => {
                self.apply_election_command(log_index, term, cmd)?
            }
            other => self.apply_resource_command(log_index, term, other)?,
        };

        self.last_applied_index = log_index;
        self.last_applied_term = term;
        Ok(outcome)
    }

    fn apply_lock_command(
        &mut self,
        log_index: u64,
        term: u64,
        cmd: ReplicatedCoordinationCommand,
    ) -> Result<ReplicatedCoordinationOutcome, ReplicatedCoordinationError> {
        match cmd {
            ReplicatedCoordinationCommand::AcquireLock {
                key,
                owner,
                lease_ticks,
                now_tick,
            } => self.apply_acquire_exclusive_lease(tenure::ExclusiveLeaseKind::Lock, tenure::ExclusiveLeaseAcquire {
                log_index,
                term,
                key,
                holder: owner,
                lease_ticks,
                now_tick,
            }),
            ReplicatedCoordinationCommand::RenewLock {
                key,
                owner,
                fence,
                lease_ticks,
                now_tick,
            } => self.apply_renew_exclusive_lease(tenure::ExclusiveLeaseKind::Lock, tenure::ExclusiveLeaseRenew {
                key,
                holder: owner,
                fence,
                lease_ticks,
                now_tick,
            }),
            ReplicatedCoordinationCommand::ReleaseLock { key, owner, fence } => {
                self.apply_release_exclusive_lease(tenure::ExclusiveLeaseKind::Lock, key, owner, fence)
            }
            other => self.apply_resource_command(log_index, term, other),
        }
    }

    fn apply_election_command(
        &mut self,
        log_index: u64,
        term: u64,
        cmd: ReplicatedCoordinationCommand,
    ) -> Result<ReplicatedCoordinationOutcome, ReplicatedCoordinationError> {
        match cmd {
            ReplicatedCoordinationCommand::CampaignLeader {
                group,
                candidate,
                lease_ticks,
                now_tick,
            } => self.apply_acquire_exclusive_lease(
                tenure::ExclusiveLeaseKind::Election,
                tenure::ExclusiveLeaseAcquire {
                    log_index,
                    term,
                    key: group,
                    holder: candidate,
                    lease_ticks,
                    now_tick,
                },
            ),
            ReplicatedCoordinationCommand::RenewLeader {
                group,
                leader,
                fence,
                lease_ticks,
                now_tick,
            } => self.apply_renew_exclusive_lease(tenure::ExclusiveLeaseKind::Election, tenure::ExclusiveLeaseRenew {
                key: group,
                holder: leader,
                fence,
                lease_ticks,
                now_tick,
            }),
            ReplicatedCoordinationCommand::StepDownLeader { group, leader, fence } => {
                self.apply_release_exclusive_lease(tenure::ExclusiveLeaseKind::Election, group, leader, fence)
            }
            other => self.apply_resource_command(log_index, term, other),
        }
    }

    fn apply_resource_command(
        &mut self,
        log_index: u64,
        term: u64,
        cmd: ReplicatedCoordinationCommand,
    ) -> Result<ReplicatedCoordinationOutcome, ReplicatedCoordinationError> {
        match cmd {
            ReplicatedCoordinationCommand::ExpireTick { now_tick } => {
                self.advance_tick(now_tick)?;
                Ok(ReplicatedCoordinationOutcome::TickExpired(self.reap_expired(now_tick)))
            }
            ReplicatedCoordinationCommand::CreateSemaphore { key, capacity } => {
                self.apply_create_semaphore(key, capacity)
            }
            ReplicatedCoordinationCommand::AcquireSemaphore {
                key,
                holder,
                permits,
                lease_ticks,
                now_tick,
            } => self.apply_acquire_semaphore(types::SemaphoreAcquireParams {
                log_index,
                term,
                key,
                holder,
                permits,
                lease_ticks,
                now_tick,
            }),
            ReplicatedCoordinationCommand::ReleaseSemaphore { key, holder, fence } => {
                self.apply_release_semaphore(key, holder, fence)
            }
            ReplicatedCoordinationCommand::CounterAdd {
                key,
                delta,
                fence_resource,
            } => self.apply_counter_add(key, delta, fence_resource),
            ReplicatedCoordinationCommand::CounterCompareAndSwap { key, expected, next } => {
                self.apply_counter_cas(key, expected, next)
            }
            other => self.apply_lock_command(log_index, term, other),
        }
    }
}
