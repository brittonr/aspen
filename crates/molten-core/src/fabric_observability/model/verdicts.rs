//! Health inputs, readiness decisions and authority decisions.

use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum HealthState {
    Healthy,
    Degraded,
    Unavailable,
    Failed,
}

impl HealthState {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Healthy => "healthy",
            Self::Degraded => "degraded",
            Self::Unavailable => "unavailable",
            Self::Failed => "failed",
        }
    }

    pub const fn severity(self) -> u8 {
        match self {
            Self::Healthy => HEALTHY_SEVERITY,
            Self::Degraded => DEGRADED_SEVERITY,
            Self::Unavailable => UNAVAILABLE_SEVERITY,
            Self::Failed => FAILED_SEVERITY,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HealthInput {
    pub schema: String,
    pub health_ref: String,
    pub context: ObservationContext,
    pub state: HealthState,
    pub diagnostic_refs: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadinessPolicy {
    pub schema: String,
    pub policy_ref: String,
    pub target_scope: ClaimScope,
    pub required_source_ids: Vec<String>,
    /// Links retained with the policy; these do not widen the scope of admitted health inputs.
    pub scope_evidence_refs: Vec<String>,
    pub allow_degraded: bool,
    pub as_of_tick: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum ReadinessDecision {
    Pass,
    Degraded,
    Unavailable,
    Deny,
}

impl ReadinessDecision {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Pass => "pass",
            Self::Degraded => "degraded",
            Self::Unavailable => "unavailable",
            Self::Deny => "deny",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HealthDecision {
    pub prior_state: HealthState,
    pub state: HealthState,
    pub readiness: ReadinessDecision,
    pub scope: ClaimScope,
    pub supporting_health_refs: Vec<String>,
    pub issues: Vec<ObservabilityIssue>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuthorityDecision {
    Admit,
    Deny,
}
