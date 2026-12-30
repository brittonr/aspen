//! Real fail-closed compute reservation actuator implementing [`crate::ports::ComputeBackendPort`].
//!
//! Enforces `molten.compute.reservation.v1` leases with deterministic isolation plans
//! ([`ReservationIsolationPlan`]), exclusive chip/device locking, non-oversubscription accounting,
//! monotonic lease-expiry reaping, and optional symlink-safe cgroup v2 materialization/teardown.

#[path = "live_actuator/lifecycle.rs"]
mod lifecycle;
#[path = "live_actuator/planner.rs"]
mod planner;
#[path = "live_actuator/probed.rs"]
mod probed;
#[cfg(test)]
#[path = "live_actuator/tests.rs"]
mod tests;
#[path = "live_actuator/types.rs"]
mod types;

pub use types::ActuatorConfig;
pub use types::PoolQuota;
pub use types::ReservationIsolationPlan;

const CGROUP_PERIOD_US: u64 = 100_000;
const DEFAULT_CPU_QUOTA_CORES: u32 = 4;

/// Real compute reservation actuator enforcing exclusive locks, capacity ceilings, lease expiry,
/// and optional cgroup v2 directory materialization/teardown.
#[derive(Debug, Clone)]
pub struct LiveComputeActuator {
    config: ActuatorConfig,
    active: std::collections::BTreeMap<String, types::ActiveRecord>,
    retired_releases: std::collections::BTreeMap<String, molten_core::compute_capacity::BackendReleaseEvidence>,
    retired_order: std::collections::VecDeque<String>,
    exclusive_locks: std::collections::BTreeMap<String, String>,
    pool_allocated: std::collections::BTreeMap<String, u64>,
}

impl LiveComputeActuator {
    /// Construct an actuator from an explicit [`ActuatorConfig`].
    #[must_use]
    pub fn new(config: ActuatorConfig) -> Self {
        Self {
            config,
            active: std::collections::BTreeMap::new(),
            retired_releases: std::collections::BTreeMap::new(),
            retired_order: std::collections::VecDeque::new(),
            exclusive_locks: std::collections::BTreeMap::new(),
            pool_allocated: std::collections::BTreeMap::new(),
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
    pub fn advance_clock(&mut self, now_epoch: u64) -> Result<(), crate::ports::BackendIssue> {
        if now_epoch < self.config.current_epoch {
            return Err(crate::ports::BackendIssue {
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

fn refused(message: impl Into<String>) -> crate::ports::BackendIssue {
    crate::ports::BackendIssue {
        message: message.into(),
        has_possible_effect: false,
    }
}
