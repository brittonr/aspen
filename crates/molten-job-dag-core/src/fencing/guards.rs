//! Guard and invariant checks for [`super::FencedOwnershipTable`].

use alloc::borrow::ToOwned;

pub(super) struct ActiveHolderCheck<'a> {
    pub job_ref: &'a str,
    pub owner_node: &'a str,
    pub fence: super::ClaimFenceToken,
    pub now_tick: u64,
}

pub(super) struct TickProgress {
    pub logical_tick: u64,
    pub now_tick: u64,
}

pub(super) fn require_non_empty(
    value: &str,
    field: molten_preserves_core::view::FieldLabel<'static>,
) -> Result<(), super::ClaimFenceError> {
    if value.trim().is_empty() {
        return Err(super::ClaimFenceError::EmptyField(field.as_str()));
    }
    Ok(())
}

pub(super) fn check_tick_monotonic(ticks: TickProgress) -> Result<(), super::ClaimFenceError> {
    if ticks.now_tick < ticks.logical_tick {
        return Err(super::ClaimFenceError::TickRegression {
            current_tick: ticks.logical_tick,
            presented_tick: ticks.now_tick,
        });
    }
    Ok(())
}

pub(super) fn verify_claim_fence(
    high_water_fence: &alloc::collections::BTreeMap<alloc::string::String, super::ClaimFenceToken>,
    job_ref: &str,
    fence: super::ClaimFenceToken,
) -> Result<(), super::ClaimFenceError> {
    if let Some(&hwm) = high_water_fence.get(job_ref)
        && fence <= hwm
    {
        return Err(super::ClaimFenceError::StaleFenceToken {
            job_ref: job_ref.to_owned(),
            high_water: hwm,
            presented: fence,
        });
    }
    if fence == super::ClaimFenceToken::ZERO {
        return Err(super::ClaimFenceError::StaleFenceToken {
            job_ref: job_ref.to_owned(),
            high_water: super::ClaimFenceToken::ZERO,
            presented: fence,
        });
    }
    Ok(())
}

pub(super) fn verify_active_holder(
    jobs: &alloc::collections::BTreeMap<alloc::string::String, super::FencedClaim>,
    high_water_fence: &alloc::collections::BTreeMap<alloc::string::String, super::ClaimFenceToken>,
    check: ActiveHolderCheck<'_>,
) -> Result<(), super::ClaimFenceError> {
    let entry = jobs
        .get(check.job_ref)
        .ok_or_else(|| super::ClaimFenceError::JobNotFound(check.job_ref.to_owned()))?;
    if entry.phase.is_terminal() {
        return Err(super::ClaimFenceError::JobTerminal {
            job_ref: check.job_ref.to_owned(),
            phase: entry.phase,
        });
    }
    if let Some(&hwm) = high_water_fence.get(check.job_ref)
        && check.fence < hwm
    {
        return Err(super::ClaimFenceError::StaleFenceToken {
            job_ref: check.job_ref.to_owned(),
            high_water: hwm,
            presented: check.fence,
        });
    }
    let Some(current_owner) = entry.owner_node.as_deref() else {
        return Err(super::ClaimFenceError::NotClaimed(check.job_ref.to_owned()));
    };
    if entry.fence != check.fence {
        return Err(super::ClaimFenceError::StaleFenceToken {
            job_ref: check.job_ref.to_owned(),
            high_water: entry.fence,
            presented: check.fence,
        });
    }
    if current_owner != check.owner_node {
        return Err(super::ClaimFenceError::OwnerMismatch {
            job_ref: check.job_ref.to_owned(),
            expected: current_owner.to_owned(),
            presented: check.owner_node.to_owned(),
        });
    }
    if check.now_tick >= entry.lease_until_tick {
        return Err(super::ClaimFenceError::LeaseExpired {
            job_ref: check.job_ref.to_owned(),
            lease_until_tick: entry.lease_until_tick,
            now_tick: check.now_tick,
        });
    }
    debug_assert_eq!(entry.fence, check.fence);
    debug_assert!(check.now_tick < entry.lease_until_tick);
    Ok(())
}
