#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum HealthState {
    Unknown,
    Starting,
    Healthy,
    Degraded,
    Failed,
    Quarantined,
    Stopped,
}

impl HealthState {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Unknown => "unknown",
            Self::Starting => "starting",
            Self::Healthy => "healthy",
            Self::Degraded => "degraded",
            Self::Failed => "failed",
            Self::Quarantined => "quarantined",
            Self::Stopped => "stopped",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum FailureClass {
    Retryable,
    Fatal,
    PolicyViolation,
    ResourceViolation,
    GenerationViolation,
}

impl FailureClass {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Retryable => "retryable",
            Self::Fatal => "fatal",
            Self::PolicyViolation => "policy-violation",
            Self::ResourceViolation => "resource-violation",
            Self::GenerationViolation => "generation-violation",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum SupervisionDecision {
    Restart,
    Quarantine,
}

/// Observed and maximum restart attempts evaluated by supervision.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RestartBudget {
    pub restart_attempts: u64,
    pub max_restart_attempts: u64,
}

pub fn plan_supervision(failure: FailureClass, budget: RestartBudget) -> SupervisionDecision {
    let is_retryable = failure == FailureClass::Retryable;
    if is_retryable && budget.restart_attempts < budget.max_restart_attempts {
        SupervisionDecision::Restart
    } else {
        SupervisionDecision::Quarantine
    }
}
