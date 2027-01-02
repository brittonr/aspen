#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum RetryBackoff {
    Fixed,
    Exponential,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum RetryJitter {
    None,
    Bounded { maximum_ticks: u64 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RetryPolicy {
    pub maximum_attempts: u64,
    pub base_backoff_ticks: u64,
    pub maximum_backoff_ticks: u64,
    pub backoff: RetryBackoff,
    pub jitter: RetryJitter,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RetryPlan {
    pub attempt: u64,
    pub delay: super::super::CheckedDuration,
    pub deadline: super::Deadline,
    pub jitter_ticks: u64,
}

/// One retry-planning request: the retried subject, its generation fence, the current instant,
/// the zero-based attempt, the policy, and any explicitly supplied entropy jitter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RetryInput<'a> {
    pub active_generation: u64,
    pub subject_id: &'a str,
    pub generation: u64,
    pub now: &'a super::super::TimeValue,
    pub attempt: u64,
    pub policy: RetryPolicy,
    pub entropy_jitter_ticks: Option<u64>,
}

// r[impl molten.fabric_time.retry_deadline_domain]
pub fn plan_retry(
    profile: &super::super::AdmittedTimeProfile,
    input: RetryInput<'_>,
) -> Result<RetryPlan, super::DeadlineLeaseError> {
    let RetryInput {
        active_generation,
        subject_id,
        generation,
        now,
        attempt,
        policy,
        entropy_jitter_ticks,
    } = input;
    validate_retry_policy(policy)?;
    if generation == 0 {
        return Err(super::DeadlineLeaseError::ZeroGeneration);
    }
    super::ensure_generation(crate::shared::GenerationCheck {
        expected: active_generation,
        actual: generation,
    })?;
    if !super::super::valid_time_id(subject_id) {
        return Err(super::DeadlineLeaseError::MalformedId {
            field: "subject-id",
            value: subject_id.to_string(),
        });
    }
    super::super::validate_time_value(profile, now).map_err(super::DeadlineLeaseError::Arithmetic)?;
    super::validate_deadline_domain(now.domain())?;
    if attempt >= policy.maximum_attempts {
        return Err(super::DeadlineLeaseError::RetryExhausted {
            attempt,
            maximum: policy.maximum_attempts,
        });
    }
    let base = match policy.backoff {
        RetryBackoff::Fixed => policy.base_backoff_ticks,
        RetryBackoff::Exponential => capped_exponential_delay(policy, attempt),
    };
    let jitter_ticks = admitted_jitter(policy.jitter, entropy_jitter_ticks)?;
    let backoff_ticks = base
        .checked_add(jitter_ticks)
        .ok_or(super::DeadlineLeaseError::Overflow)?
        .min(policy.maximum_backoff_ticks);
    let delay = super::super::CheckedDuration {
        profile_ref: profile.profile_ref.clone(),
        domain: now.domain(),
        ticks: backoff_ticks,
    };
    let target =
        super::super::checked_add_duration(profile, now, &delay).map_err(super::DeadlineLeaseError::Arithmetic)?;
    debug_assert!(attempt < policy.maximum_attempts);
    debug_assert!(delay.ticks <= policy.maximum_backoff_ticks);
    Ok(RetryPlan {
        attempt,
        delay,
        deadline: super::Deadline {
            profile_ref: profile.profile_ref.clone(),
            subject_id: subject_id.to_string(),
            generation,
            target,
            uncertainty_ticks: 0,
        },
        jitter_ticks,
    })
}

fn admitted_jitter(jitter: RetryJitter, entropy_jitter_ticks: Option<u64>) -> Result<u64, super::DeadlineLeaseError> {
    match jitter {
        RetryJitter::None => {
            if entropy_jitter_ticks.is_some() {
                return Err(super::DeadlineLeaseError::JitterOutOfBounds {
                    actual: entropy_jitter_ticks.unwrap_or_default(),
                    maximum: 0,
                });
            }
            Ok(0)
        }
        RetryJitter::Bounded { maximum_ticks } => {
            let supplied = entropy_jitter_ticks.ok_or(super::DeadlineLeaseError::JitterRequired)?;
            if supplied > maximum_ticks {
                return Err(super::DeadlineLeaseError::JitterOutOfBounds {
                    actual: supplied,
                    maximum: maximum_ticks,
                });
            }
            Ok(supplied)
        }
    }
}

// r[impl molten.audit_f12.saturation]
// r[impl molten.audit_f12.bounds]
fn capped_exponential_delay(policy: RetryPolicy, attempt: u64) -> u64 {
    // An admitted policy already bounds the base delay, so the width guard and the
    // checked multiply are the only loss paths: a shift at or beyond the integer
    // width saturates, and a product that loses high bits saturates.
    if attempt >= u64::from(u64::BITS) {
        return policy.maximum_backoff_ticks;
    }
    let multiplier = 1_u64 << attempt;
    policy
        .base_backoff_ticks
        .checked_mul(multiplier)
        .unwrap_or(policy.maximum_backoff_ticks)
        .min(policy.maximum_backoff_ticks)
}

fn validate_retry_policy(policy: RetryPolicy) -> Result<(), super::DeadlineLeaseError> {
    if policy.maximum_attempts == 0 || policy.base_backoff_ticks == 0 || policy.maximum_backoff_ticks == 0 {
        return Err(super::DeadlineLeaseError::InvalidRetryPolicy);
    }
    if policy.base_backoff_ticks > policy.maximum_backoff_ticks
        || matches!(policy.jitter, RetryJitter::Bounded { maximum_ticks: 0 })
    {
        return Err(super::DeadlineLeaseError::InvalidRetryPolicy);
    }
    Ok(())
}
