//! Guard and invariant checks for [`super::FencedJobOwnershipRegistry`].

use alloc::borrow::ToOwned;

pub(super) struct ActiveHolderCheck<'a> {
    pub job_ref: &'a str,
    pub owner_node: &'a str,
    pub fence: super::JobFenceToken,
    pub now_tick: u64,
}

pub(super) fn require_non_empty(value: &str, field: &'static str) -> Result<(), super::JobFenceError> {
    if value.trim().is_empty() {
        return Err(super::JobFenceError::EmptyField(field));
    }
    Ok(())
}

pub(super) fn check_tick_monotonic(logical_tick: u64, now_tick: u64) -> Result<(), super::JobFenceError> {
    if now_tick < logical_tick {
        return Err(super::JobFenceError::TickRegression {
            current_tick: logical_tick,
            presented_tick: now_tick,
        });
    }
    Ok(())
}

pub(super) fn verify_claim_fence(
    high_water_fence: &alloc::collections::BTreeMap<alloc::string::String, super::JobFenceToken>,
    job_ref: &str,
    fence: super::JobFenceToken,
) -> Result<(), super::JobFenceError> {
    if let Some(&hwm) = high_water_fence.get(job_ref)
        && fence <= hwm
    {
        return Err(super::JobFenceError::StaleFenceToken {
            job_ref: job_ref.to_owned(),
            high_water: hwm,
            presented: fence,
        });
    }
    if fence == super::JobFenceToken::ZERO {
        return Err(super::JobFenceError::StaleFenceToken {
            job_ref: job_ref.to_owned(),
            high_water: super::JobFenceToken::ZERO,
            presented: fence,
        });
    }
    Ok(())
}

pub(super) fn verify_active_holder(
    jobs: &alloc::collections::BTreeMap<alloc::string::String, super::FencedJobClaim>,
    high_water_fence: &alloc::collections::BTreeMap<alloc::string::String, super::JobFenceToken>,
    check: ActiveHolderCheck<'_>,
) -> Result<(), super::JobFenceError> {
    let entry = jobs.get(check.job_ref).ok_or_else(|| super::JobFenceError::JobNotFound(check.job_ref.to_owned()))?;
    if entry.phase.is_terminal() {
        return Err(super::JobFenceError::JobTerminal {
            job_ref: check.job_ref.to_owned(),
            phase: entry.phase,
        });
    }
    if let Some(&hwm) = high_water_fence.get(check.job_ref)
        && check.fence < hwm
    {
        return Err(super::JobFenceError::StaleFenceToken {
            job_ref: check.job_ref.to_owned(),
            high_water: hwm,
            presented: check.fence,
        });
    }
    let Some(current_owner) = entry.owner_node.as_deref() else {
        return Err(super::JobFenceError::NotClaimed(check.job_ref.to_owned()));
    };
    if entry.fence != check.fence {
        return Err(super::JobFenceError::StaleFenceToken {
            job_ref: check.job_ref.to_owned(),
            high_water: entry.fence,
            presented: check.fence,
        });
    }
    if current_owner != check.owner_node {
        return Err(super::JobFenceError::OwnerMismatch {
            job_ref: check.job_ref.to_owned(),
            expected: current_owner.to_owned(),
            presented: check.owner_node.to_owned(),
        });
    }
    if check.now_tick >= entry.lease_until_tick {
        return Err(super::JobFenceError::LeaseExpired {
            job_ref: check.job_ref.to_owned(),
            lease_until_tick: entry.lease_until_tick,
            now_tick: check.now_tick,
        });
    }
    Ok(())
}
