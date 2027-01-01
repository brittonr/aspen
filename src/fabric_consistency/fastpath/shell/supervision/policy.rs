//! The typed supervision policy of the fast-path shell: how many failures it tolerates in a
//! sliding window, the backoff before each restart, and how long a graceful drain may take.
//!
//! Every bound is an explicit field; [`SupervisionPolicy::validate`] refuses a zero window,
//! backoff, multiplier, or drain timeout, an inverted backoff range, and a restart budget past
//! [`MAX_SUPERVISED_RESTARTS`], so the supervisor's failure history stays bounded.

/// The largest restart budget a policy may declare; the failure history holds one more.
pub const MAX_SUPERVISED_RESTARTS: u32 = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SupervisionPolicy {
    /// Failures tolerated within `restart_window`; one more exhausts the budget for good.
    pub max_restarts: u32,
    pub restart_window: std::time::Duration,
    /// The backoff after the first failure in the window, multiplied by `backoff_multiplier` for
    /// each further one, up to `max_backoff`.
    pub initial_backoff: std::time::Duration,
    pub max_backoff: std::time::Duration,
    pub backoff_multiplier: u32,
    /// How long a graceful drain waits for pending submissions before stopping anyway.
    pub drain_timeout: std::time::Duration,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum SupervisionIssue {
    RestartBudgetUnbounded,
    ZeroRestartWindow,
    ZeroBackoff,
    BackoffInverted,
    ZeroMultiplier,
    ZeroDrainTimeout,
}

impl std::fmt::Display for SupervisionIssue {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let code = match self {
            Self::RestartBudgetUnbounded => "restart-budget-unbounded",
            Self::ZeroRestartWindow => "zero-restart-window",
            Self::ZeroBackoff => "zero-backoff",
            Self::BackoffInverted => "backoff-inverted",
            Self::ZeroMultiplier => "zero-multiplier",
            Self::ZeroDrainTimeout => "zero-drain-timeout",
        };
        formatter.write_str(code)
    }
}

impl SupervisionPolicy {
    /// Every issue of the policy, in order; empty for a usable policy.
    pub fn issues(&self) -> Vec<SupervisionIssue> {
        let ticks = super::super::telemetry::clock::ticks;
        [
            (self.max_restarts > MAX_SUPERVISED_RESTARTS).then_some(SupervisionIssue::RestartBudgetUnbounded),
            (ticks(self.restart_window) == 0).then_some(SupervisionIssue::ZeroRestartWindow),
            (ticks(self.initial_backoff) == 0).then_some(SupervisionIssue::ZeroBackoff),
            (self.initial_backoff > self.max_backoff).then_some(SupervisionIssue::BackoffInverted),
            (self.backoff_multiplier == 0).then_some(SupervisionIssue::ZeroMultiplier),
            (ticks(self.drain_timeout) == 0).then_some(SupervisionIssue::ZeroDrainTimeout),
        ]
        .into_iter()
        .flatten()
        .collect()
    }

    pub fn validate(&self) -> crate::failures::Result<()> {
        let issues = self.issues();
        if issues.is_empty() {
            return Ok(());
        }
        let issues: Vec<String> = issues.iter().map(ToString::to_string).collect();
        Err(crate::failures::Failure::invalid_harness(format!(
            "fast-path supervision policy is invalid: {}",
            issues.join(", ")
        )))
    }

    /// The backoff in ticks after the `failures`-th failure within the window.
    pub(crate) fn backoff_ticks(&self, failures: usize) -> u64 {
        let max = super::super::telemetry::clock::ticks(self.max_backoff);
        (1..failures).fold(super::super::telemetry::clock::ticks(self.initial_backoff).min(max), |backoff, _| {
            backoff.saturating_mul(u64::from(self.backoff_multiplier)).min(max)
        })
    }
}
