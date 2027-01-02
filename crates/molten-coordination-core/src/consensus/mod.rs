//! Deterministic Raft-replicated coordination state machine (`#![no_std]` + `alloc`).
//!
//! Applies committed Raft log entries `(log_index, term, ReplicatedControlCommand)` to
//! distributed mutex locks with monotonic fencing tokens, TTL leases expired strictly by explicit
//! logical fabric tick (zero wall-clock nondeterminism), semaphores, atomic counters, and leader
//! elections, with canonical Preserves snapshot/restore roundtrip.

mod fault;
mod fencing;
mod semaphores;
mod snapshot;
mod tenure;
mod types;

pub use fault::ReplicatedControlError;
pub use semaphores::semaphore_resource_key;
pub use snapshot::REPLICATED_COORDINATION_SNAPSHOT_SCHEMA;
pub use tenure::election_resource_key;
pub use tenure::lock_resource_key;
pub use types::*;

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

const MAX_REPLICATED_RESOURCES: usize = 4_096;

/// Pure deterministic Raft-replicated coordination state machine.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ReplicatedControlState {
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

impl ReplicatedControlState {
    pub fn new() -> Self {
        Self {
            next_fence_sequence: 1,
            ..Self::default()
        }
    }

    /// Deterministically apply one committed Raft log entry `(position, cmd)`.
    ///
    /// Never reads wall-clock time; all lease expirations derive solely from explicit `now_tick`
    /// values carried in committed commands.
    pub fn apply_committed(
        &mut self,
        position: LogEntryPosition,
        cmd: ReplicatedControlCommand,
    ) -> Result<ReplicatedControlOutcome, ReplicatedControlError> {
        if position.log_index == 0 || position.log_index <= self.last_applied_index {
            return Err(ReplicatedControlError::NonMonotonicLogIndex {
                last_applied_index: self.last_applied_index,
                presented_index: position.log_index,
            });
        }
        if position.term < self.last_applied_term {
            return Err(ReplicatedControlError::TermRegression {
                last_applied_term: self.last_applied_term,
                presented_term: position.term,
            });
        }

        let outcome = match cmd {
            ReplicatedControlCommand::AcquireLock { .. }
            | ReplicatedControlCommand::RenewLock { .. }
            | ReplicatedControlCommand::ReleaseLock { .. } => self.apply_lock_command(position, cmd)?,
            ReplicatedControlCommand::CampaignLeader { .. }
            | ReplicatedControlCommand::RenewLeader { .. }
            | ReplicatedControlCommand::StepDownLeader { .. } => self.apply_election_command(position, cmd)?,
            other => self.apply_resource_command(position, other)?,
        };

        self.last_applied_index = position.log_index;
        self.last_applied_term = position.term;
        debug_assert_eq!(self.last_applied_index, position.log_index);
        debug_assert_eq!(self.last_applied_term, position.term);
        Ok(outcome)
    }

    fn apply_lock_command(
        &mut self,
        position: LogEntryPosition,
        cmd: ReplicatedControlCommand,
    ) -> Result<ReplicatedControlOutcome, ReplicatedControlError> {
        match cmd {
            ReplicatedControlCommand::AcquireLock {
                key,
                owner,
                lease_ticks,
                now_tick,
            } => tenure::apply_acquire_exclusive_lease(
                self,
                tenure::ExclusiveLeaseKind::Lock,
                tenure::ExclusiveLeaseAcquire {
                    log_index: position.log_index,
                    term: position.term,
                    key,
                    holder: owner,
                    lease_ticks,
                    now_tick,
                },
            ),
            ReplicatedControlCommand::RenewLock {
                key,
                owner,
                fence,
                lease_ticks,
                now_tick,
            } => tenure::apply_renew_exclusive_lease(
                self,
                tenure::ExclusiveLeaseKind::Lock,
                tenure::ExclusiveLeaseRenew {
                    key,
                    holder: owner,
                    fence,
                    lease_ticks,
                    now_tick,
                },
            ),
            ReplicatedControlCommand::ReleaseLock { key, owner, fence } => tenure::apply_release_exclusive_lease(
                self,
                tenure::ExclusiveLeaseKind::Lock,
                tenure::LeaseOwner { key, holder: owner },
                fence,
            ),
            other => self.apply_resource_command(position, other),
        }
    }

    fn apply_election_command(
        &mut self,
        position: LogEntryPosition,
        cmd: ReplicatedControlCommand,
    ) -> Result<ReplicatedControlOutcome, ReplicatedControlError> {
        match cmd {
            ReplicatedControlCommand::CampaignLeader {
                group,
                candidate,
                lease_ticks,
                now_tick,
            } => tenure::apply_acquire_exclusive_lease(
                self,
                tenure::ExclusiveLeaseKind::Election,
                tenure::ExclusiveLeaseAcquire {
                    log_index: position.log_index,
                    term: position.term,
                    key: group,
                    holder: candidate,
                    lease_ticks,
                    now_tick,
                },
            ),
            ReplicatedControlCommand::RenewLeader {
                group,
                leader,
                fence,
                lease_ticks,
                now_tick,
            } => tenure::apply_renew_exclusive_lease(
                self,
                tenure::ExclusiveLeaseKind::Election,
                tenure::ExclusiveLeaseRenew {
                    key: group,
                    holder: leader,
                    fence,
                    lease_ticks,
                    now_tick,
                },
            ),
            ReplicatedControlCommand::StepDownLeader { group, leader, fence } => tenure::apply_release_exclusive_lease(
                self,
                tenure::ExclusiveLeaseKind::Election,
                tenure::LeaseOwner {
                    key: group,
                    holder: leader,
                },
                fence,
            ),
            other => self.apply_resource_command(position, other),
        }
    }

    fn apply_resource_command(
        &mut self,
        position: LogEntryPosition,
        cmd: ReplicatedControlCommand,
    ) -> Result<ReplicatedControlOutcome, ReplicatedControlError> {
        match cmd {
            ReplicatedControlCommand::ExpireTick { now_tick } => {
                self.advance_tick(now_tick)?;
                Ok(ReplicatedControlOutcome::TickExpired(self.reap_expired(now_tick)))
            }
            ReplicatedControlCommand::CreateSemaphore { key, max_permits } => {
                semaphores::apply_create_semaphore(self, key, max_permits)
            }
            ReplicatedControlCommand::AcquireSemaphore {
                key,
                holder,
                permits,
                lease_ticks,
                now_tick,
            } => semaphores::apply_acquire_semaphore(self, types::SemaphoreAcquireParams {
                log_index: position.log_index,
                term: position.term,
                key,
                holder,
                permits,
                lease_ticks,
                now_tick,
            }),
            ReplicatedControlCommand::ReleaseSemaphore { key, holder, fence } => {
                semaphores::apply_release_semaphore(self, semaphores::SemaphoreReleaseInput { key, holder, fence })
            }
            ReplicatedControlCommand::CounterAdd {
                key,
                delta,
                fence_resource,
            } => semaphores::apply_counter_add(self, key, delta, fence_resource),
            ReplicatedControlCommand::CounterCompareAndSwap { key, expected, next } => {
                semaphores::apply_counter_cas(self, semaphores::CounterCasInput { key, expected, next })
            }
            other => self.apply_lock_command(position, other),
        }
    }
}
