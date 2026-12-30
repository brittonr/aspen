//! Pure `#![no_std]` reliability SLO regression & auto-rollback gate for Wave 9 shadow-rebased
//! live upgrades (`r[aspen.w9.shadow_live_upgrade]`).

/// Maximum parts-per-million value (100%).
pub const PPM_SCALE: u64 = 1_000_000;

/// SLO policy governing admission and post-cutover auto-rollback of a shadow live upgrade.
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ShadowUpgradeSloPolicy {
    pub max_p99_latency_us: u64,
    pub max_latency_regression_us: u64,
    pub max_error_rate_ppm: u64,
    pub min_availability_ppm: u64,
    pub max_linearizability_violations: u64,
    pub max_rollback_latency_ms: u64,
    pub min_shadow_sample_count: u64,
}

impl Default for ShadowUpgradeSloPolicy {
    fn default() -> Self {
        Self {
            max_p99_latency_us: 25_000,
            max_latency_regression_us: 5_000,
            max_error_rate_ppm: 1_000,
            min_availability_ppm: 999_000,
            max_linearizability_violations: 0,
            max_rollback_latency_ms: 500,
            min_shadow_sample_count: 100,
        }
    }
}

/// Typed rollback-drill observation preventing inconsistent latency/pass pairings.
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum RollbackDrillOutcome {
    Passed { latency_ms: u64 },
    Failed,
}

/// Observed reliability telemetry from shadow execution or post-promotion canary monitoring.
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ShadowUpgradeSloObservation {
    pub baseline_p99_latency_us: u64,
    pub shadow_p99_latency_us: u64,
    pub shadow_error_rate_ppm: u64,
    pub shadow_availability_ppm: u64,
    pub linearizability_violations: u64,
    pub shadow_sample_count: u64,
    pub rollback_drill: RollbackDrillOutcome,
}

/// Exact typed fail-closed errors / auto-rollback triggers for shadow upgrade SLO evaluation.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ShadowSloError {
    InvalidPolicy {
        field: &'static str,
    },
    InsufficientSamples {
        observed: u64,
        required: u64,
    },
    LatencyLimitExceeded {
        observed_us: u64,
        max_us: u64,
    },
    LatencyRegressed {
        baseline_us: u64,
        observed_us: u64,
        max_delta_us: u64,
    },
    ErrorRateExceeded {
        observed_ppm: u64,
        max_ppm: u64,
    },
    AvailabilityBelowFloor {
        observed_ppm: u64,
        min_ppm: u64,
    },
    LinearizabilityViolation {
        observed: u64,
        max_allowed: u64,
    },
    RollbackDrillFailed,
    RollbackLatencyExceeded {
        observed_ms: u64,
        max_ms: u64,
    },
}

impl core::fmt::Display for ShadowSloError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::InvalidPolicy { field } => write!(f, "invalid shadow SLO policy field '{field}'"),
            Self::InsufficientSamples { observed, required } => {
                write!(f, "shadow SLO sample count {observed} is below required minimum {required}")
            }
            Self::LatencyLimitExceeded { observed_us, max_us } => {
                write!(f, "shadow p99 latency {observed_us}us exceeds limit {max_us}us")
            }
            Self::LatencyRegressed {
                baseline_us,
                observed_us,
                max_delta_us,
            } => write!(
                f,
                "shadow p99 latency regressed from {baseline_us}us to {observed_us}us (max delta {max_delta_us}us)"
            ),
            Self::ErrorRateExceeded { observed_ppm, max_ppm } => {
                write!(f, "shadow error rate {observed_ppm}ppm exceeds limit {max_ppm}ppm")
            }
            Self::AvailabilityBelowFloor { observed_ppm, min_ppm } => {
                write!(f, "shadow availability {observed_ppm}ppm fell below floor {min_ppm}ppm")
            }
            Self::LinearizabilityViolation { observed, max_allowed } => {
                write!(f, "linearizability violations {observed} exceeded maximum {max_allowed}")
            }
            Self::RollbackDrillFailed => write!(f, "shadow rollback drill did not pass"),
            Self::RollbackLatencyExceeded { observed_ms, max_ms } => {
                write!(f, "shadow rollback drill latency {observed_ms}ms exceeded limit {max_ms}ms")
            }
        }
    }
}

impl core::error::Error for ShadowSloError {}

/// Decision classifying whether a live service upgrade may promote or must auto-rollback.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ShadowSloDecision {
    AdmitPromotion {
        latency_delta_us: u64,
        headroom_error_ppm: u64,
        headroom_availability_ppm: u64,
    },
    AutoRollback(ShadowSloError),
}

impl ShadowSloDecision {
    #[must_use]
    pub const fn is_admitted(self) -> bool {
        matches!(self, Self::AdmitPromotion { .. })
    }
}

/// Validate `policy` and evaluate `observation` fail-closed.
///
/// # Errors
/// Returns exact [`ShadowSloError`] if the policy is invalid or any SLO / non-regression /
/// rollback-drill invariant fails.
// r[impl aspen.w9.shadow_live_upgrade]
pub fn evaluate_shadow_upgrade_slo(
    policy: &ShadowUpgradeSloPolicy,
    observation: &ShadowUpgradeSloObservation,
) -> Result<ShadowSloDecision, ShadowSloError> {
    validate_policy(policy)?;

    if observation.shadow_sample_count < policy.min_shadow_sample_count {
        return Err(ShadowSloError::InsufficientSamples {
            observed: observation.shadow_sample_count,
            required: policy.min_shadow_sample_count,
        });
    }
    if observation.shadow_p99_latency_us > policy.max_p99_latency_us {
        return Err(ShadowSloError::LatencyLimitExceeded {
            observed_us: observation.shadow_p99_latency_us,
            max_us: policy.max_p99_latency_us,
        });
    }
    let latency_delta_us = observation.shadow_p99_latency_us.saturating_sub(observation.baseline_p99_latency_us);
    if latency_delta_us > policy.max_latency_regression_us {
        return Err(ShadowSloError::LatencyRegressed {
            baseline_us: observation.baseline_p99_latency_us,
            observed_us: observation.shadow_p99_latency_us,
            max_delta_us: policy.max_latency_regression_us,
        });
    }
    if observation.shadow_error_rate_ppm > policy.max_error_rate_ppm {
        return Err(ShadowSloError::ErrorRateExceeded {
            observed_ppm: observation.shadow_error_rate_ppm,
            max_ppm: policy.max_error_rate_ppm,
        });
    }
    if observation.shadow_availability_ppm < policy.min_availability_ppm {
        return Err(ShadowSloError::AvailabilityBelowFloor {
            observed_ppm: observation.shadow_availability_ppm,
            min_ppm: policy.min_availability_ppm,
        });
    }
    if observation.linearizability_violations > policy.max_linearizability_violations {
        return Err(ShadowSloError::LinearizabilityViolation {
            observed: observation.linearizability_violations,
            max_allowed: policy.max_linearizability_violations,
        });
    }
    match observation.rollback_drill {
        RollbackDrillOutcome::Failed => return Err(ShadowSloError::RollbackDrillFailed),
        RollbackDrillOutcome::Passed { latency_ms } => {
            if latency_ms > policy.max_rollback_latency_ms {
                return Err(ShadowSloError::RollbackLatencyExceeded {
                    observed_ms: latency_ms,
                    max_ms: policy.max_rollback_latency_ms,
                });
            }
        }
    }

    Ok(ShadowSloDecision::AdmitPromotion {
        latency_delta_us,
        headroom_error_ppm: policy.max_error_rate_ppm.saturating_sub(observation.shadow_error_rate_ppm),
        headroom_availability_ppm: observation.shadow_availability_ppm.saturating_sub(policy.min_availability_ppm),
    })
}

/// Classify a live observation directly into either [`ShadowSloDecision::AdmitPromotion`] or
/// [`ShadowSloDecision::AutoRollback`] for autonomous rollback loops.
#[must_use]
pub fn decide_promotion_or_rollback(
    policy: &ShadowUpgradeSloPolicy,
    observation: &ShadowUpgradeSloObservation,
) -> ShadowSloDecision {
    match evaluate_shadow_upgrade_slo(policy, observation) {
        Ok(decision) => decision,
        Err(reason) => ShadowSloDecision::AutoRollback(reason),
    }
}

fn validate_policy(policy: &ShadowUpgradeSloPolicy) -> Result<(), ShadowSloError> {
    if policy.max_p99_latency_us == 0 {
        return Err(ShadowSloError::InvalidPolicy {
            field: "max_p99_latency_us",
        });
    }
    if policy.max_error_rate_ppm > PPM_SCALE {
        return Err(ShadowSloError::InvalidPolicy {
            field: "max_error_rate_ppm",
        });
    }
    if policy.min_availability_ppm == 0 || policy.min_availability_ppm > PPM_SCALE {
        return Err(ShadowSloError::InvalidPolicy {
            field: "min_availability_ppm",
        });
    }
    if policy.min_shadow_sample_count == 0 {
        return Err(ShadowSloError::InvalidPolicy {
            field: "min_shadow_sample_count",
        });
    }
    if policy.max_rollback_latency_ms == 0 {
        return Err(ShadowSloError::InvalidPolicy {
            field: "max_rollback_latency_ms",
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn healthy_observation() -> ShadowUpgradeSloObservation {
        ShadowUpgradeSloObservation {
            baseline_p99_latency_us: 10_000,
            shadow_p99_latency_us: 12_500,
            shadow_error_rate_ppm: 200,
            shadow_availability_ppm: 999_800,
            linearizability_violations: 0,
            shadow_sample_count: 500,
            rollback_drill: RollbackDrillOutcome::Passed { latency_ms: 120 },
        }
    }

    #[test]
    // r[verify aspen.w9.shadow_live_upgrade]
    fn admits_healthy_shadow_slo_and_triggers_auto_rollback_on_every_regression() -> Result<(), ShadowSloError> {
        let policy = ShadowUpgradeSloPolicy::default();
        let healthy = healthy_observation();

        let verdict = evaluate_shadow_upgrade_slo(&policy, &healthy)?;
        assert_eq!(verdict, ShadowSloDecision::AdmitPromotion {
            latency_delta_us: 2_500,
            headroom_error_ppm: 800,
            headroom_availability_ppm: 800,
        });
        assert!(verdict.is_admitted());

        // Latency regression triggers rollback.
        let mut slow_delta = healthy;
        slow_delta.shadow_p99_latency_us = 16_000;
        assert_eq!(
            decide_promotion_or_rollback(&policy, &slow_delta),
            ShadowSloDecision::AutoRollback(ShadowSloError::LatencyRegressed {
                baseline_us: 10_000,
                observed_us: 16_000,
                max_delta_us: 5_000,
            })
        );

        // Linearizability violation triggers rollback.
        let mut lin_bad = healthy;
        lin_bad.linearizability_violations = 1;
        assert_eq!(
            evaluate_shadow_upgrade_slo(&policy, &lin_bad),
            Err(ShadowSloError::LinearizabilityViolation {
                observed: 1,
                max_allowed: 0,
            })
        );

        // Failed rollback drill triggers rollback/denial.
        let mut no_rollback = healthy;
        no_rollback.rollback_drill = RollbackDrillOutcome::Failed;
        assert_eq!(evaluate_shadow_upgrade_slo(&policy, &no_rollback), Err(ShadowSloError::RollbackDrillFailed));

        // Availability drop triggers rollback.
        let mut avail_drop = healthy;
        avail_drop.shadow_availability_ppm = 990_000;
        assert_eq!(
            evaluate_shadow_upgrade_slo(&policy, &avail_drop),
            Err(ShadowSloError::AvailabilityBelowFloor {
                observed_ppm: 990_000,
                min_ppm: 999_000,
            })
        );

        // Insufficient samples fails closed.
        let mut few_samples = healthy;
        few_samples.shadow_sample_count = 10;
        assert_eq!(
            evaluate_shadow_upgrade_slo(&policy, &few_samples),
            Err(ShadowSloError::InsufficientSamples {
                observed: 10,
                required: 100,
            })
        );
        Ok(())
    }
}
