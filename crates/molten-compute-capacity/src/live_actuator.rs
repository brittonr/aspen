//! Real fail-closed compute reservation actuator implementing [`crate::ports::ComputeBackendPort`].
//!
//! Enforces `molten.compute.reservation.v1` leases with deterministic isolation plans
//! ([`ReservationIsolationPlan`]), exclusive chip/device locking, non-oversubscription accounting,
//! monotonic lease-expiry reaping, and optional symlink-safe cgroup v2 materialization/teardown.

mod lifecycle;
mod planner;
mod probed;
#[cfg(test)]
mod tests;
mod types;

use std::collections::BTreeMap;
use std::collections::VecDeque;

use molten_core::compute_capacity::BackendReleaseEvidence;
use types::ActiveRecord;
pub use types::ActuatorConfig;
pub use types::PoolQuota;
pub use types::ReservationIsolationPlan;

use crate::ports::BackendIssue;

const CGROUP_PERIOD_US: u64 = 100_000;
const DEFAULT_CPU_QUOTA_CORES: u32 = 4;

/// Real compute reservation actuator enforcing exclusive locks, capacity ceilings, lease expiry,
/// and optional cgroup v2 directory materialization/teardown.
#[derive(Debug, Clone)]
pub struct LiveComputeActuator {
    config: ActuatorConfig,
    active: BTreeMap<String, ActiveRecord>,
    retired_releases: BTreeMap<String, BackendReleaseEvidence>,
    retired_order: VecDeque<String>,
    exclusive_locks: BTreeMap<String, String>,
    pool_allocated: BTreeMap<String, u64>,
}

impl LiveComputeActuator {
    /// Construct an actuator from an explicit [`ActuatorConfig`].
    #[must_use]
    pub fn new(config: ActuatorConfig) -> Self {
        Self {
            config,
            active: BTreeMap::new(),
            retired_releases: BTreeMap::new(),
            retired_order: VecDeque::new(),
            exclusive_locks: BTreeMap::new(),
            pool_allocated: BTreeMap::new(),
        }
    }

    /// Current monotonic epoch enforced by the actuator.
    #[must_use]
    pub const fn current_epoch(&self) -> u64 {
        self.config.current_epoch
    }

    /// Number of currently active reservations.
    #[must_use]
    pub fn active_count(&self) -> u64 {
        self.active.len() as u64
    }

    /// Number of retained retired release records (capped at
    /// [`molten_core::compute_capacity::MAX_ITEMS`]).
    #[must_use]
    pub fn retired_count(&self) -> u64 {
        self.retired_releases.len() as u64
    }

    /// Inspect the active [`ReservationIsolationPlan`] for `allocation_id`, if active.
    #[must_use]
    pub fn active_plan(&self, allocation_id: &str) -> Option<&ReservationIsolationPlan> {
        self.active.get(allocation_id).map(|rec| &rec.plan)
    }

    /// Check whether `resource_key` (pool ID or device path) is currently exclusively locked.
    #[must_use]
    pub fn is_resource_locked(&self, resource_key: &str) -> bool {
        self.exclusive_locks.contains_key(resource_key)
    }

    /// Current allocated quantity on `pool_id`.
    #[must_use]
    pub fn pool_allocated(&self, pool_id: &str) -> u64 {
        self.pool_allocated.get(pool_id).copied().unwrap_or(0)
    }

    /// Advance the actuator's monotonic clock. Rejects backwards jumps fail-closed.
    pub fn advance_clock(&mut self, now_epoch: u64) -> Result<(), BackendIssue> {
        if now_epoch < self.config.current_epoch {
            return Err(BackendIssue {
                message: format!(
                    "non-monotonic epoch {now_epoch} precedes actuator clock {}",
                    self.config.current_epoch
                ),
                has_possible_effect: false,
            });
        }
        self.config.current_epoch = now_epoch;
        Ok(())
    }
}

fn refused(message: impl Into<String>) -> BackendIssue {
    BackendIssue {
        message: message.into(),
        has_possible_effect: false,
    }
}
