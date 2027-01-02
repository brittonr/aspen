//! Coordination time: clock samples, the clock port, sample admission, lease expiry, and the pure
//! core of a clock basis change.
//!
//! Coordination never reads time from requests or derives it from mutation counts. A runtime
//! samples its clock port once per admitted mutation; which clocks a runtime may hold (the sealed
//! live node monotonic clock in production, deterministic clocks in simulations and fixtures) is
//! decided by the shell that implements the port.

/// One reading of the coordination clock: ticks on a named time basis.
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ControlTimeSample {
    pub time_basis_ref: String,
    pub ticks: u64,
}

/// The retiring and the new basis's ticks at one reading of a shared instant source.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SharedClockReading {
    pub retiring_ticks: u64,
    pub next_ticks: u64,
}

// r[impl molten.coordination.truthful_tokens_assertions_and_expiry]
/// The coordination time port a runtime holds. Each sample reads the clock once on its basis; a
/// sampling failure is an infrastructure error of the port's own type, returned with its class,
/// never a decision.
pub trait CoordinationClockPort {
    type Error;

    /// The shell's proof that it admitted a clock: [`crate::machine::ControlRuntime::build`]
    /// and [`crate::regime::commit_clock_transition`] take one by value. A shell seals its port by
    /// making this a type only it can construct, so code outside the shell can neither build a
    /// runtime on a clock nor move a runtime to a clock (or a shared reading) the shell did not
    /// admit.
    type Admission;

    /// The basis every sample of this clock is taken on.
    fn time_basis_ref(&self) -> &str;

    /// Reads the clock once.
    fn sample(&mut self) -> core::result::Result<ControlTimeSample, Self::Error>;
}

/// Admits a clock sample for the next mutation of `state`: it must come from the committed time
/// basis, may not regress, and may not pass [`MAX_COORDINATION_TIME_TICKS`], so every lease expiry
/// stays representable.
pub fn admit_time_sample(
    state: &crate::committed::ControlState,
    sample: &ControlTimeSample,
) -> crate::denial::Result<u64> {
    if sample.time_basis_ref != state.time_basis_ref {
        return Err(crate::denial::ControlError::TimeBasisMismatch {
            sample_basis_ref: sample.time_basis_ref.clone(),
            committed_basis_ref: state.time_basis_ref.clone(),
        });
    }
    if sample.ticks < state.time_ticks {
        return Err(crate::denial::ControlError::TimeRegression {
            sample_ticks: sample.ticks,
            committed_ticks: state.time_ticks,
        });
    }
    ensure_time_representable(sample.ticks)?;
    Ok(sample.ticks)
}

fn ensure_time_representable(ticks: u64) -> crate::denial::Result<()> {
    if ticks > crate::vocab::MAX_COORDINATION_TIME_TICKS {
        return Err(crate::denial::ControlError::TimeExhausted { ticks });
    }
    Ok(())
}

/// Lease expiry for a lock acquire or election granted at clock reading `now`. `ttl` is the
/// requested lease length; without one the lease lasts [`DEFAULT_COORDINATION_LEASE_TICKS`].
pub fn lease_expiry(ttl: Option<u64>, now: u64) -> crate::denial::Result<u64> {
    let ttl = ttl.unwrap_or(crate::vocab::DEFAULT_COORDINATION_LEASE_TICKS);
    if ttl == 0 || ttl > crate::vocab::MAX_COORDINATION_LEASE_TICKS {
        return Err(crate::denial::ControlError::LeaseTtl { ttl });
    }
    now.checked_add(ttl)
        .ok_or(crate::denial::ControlError::Denied("coordination lease expiry overflows clock ticks"))
}

/// The two samples a clock basis change records, from one shared reading of both bases. The
/// retiring reading may not regress below the committed time.
pub fn clock_transition_samples(
    state: &crate::committed::ControlState,
    next_time_basis_ref: &str,
    reading: SharedClockReading,
) -> crate::denial::Result<(ControlTimeSample, ControlTimeSample)> {
    if reading.retiring_ticks < state.time_ticks {
        return Err(crate::denial::ControlError::RetiringReadingRegression {
            reading_ticks: reading.retiring_ticks,
            committed_ticks: state.time_ticks,
        });
    }
    let from = ControlTimeSample {
        time_basis_ref: state.time_basis_ref.clone(),
        ticks: reading.retiring_ticks,
    };
    let to = ControlTimeSample {
        time_basis_ref: next_time_basis_ref.to_owned(),
        ticks: reading.next_ticks,
    };
    Ok((from, to))
}

// r[impl molten.coordination.truthful_tokens_assertions_and_expiry]
/// Pure core of a clock epoch change: moves committed time to the new basis start `to` and
/// re-anchors each lease to expire its remaining TTL after that start. The remaining TTL is the old
/// expiry minus `from.ticks`, the latest observation of the retiring basis, saturating at zero.
/// Fencing state is untouched.
pub fn rebase_control_time(
    state: &crate::committed::ControlState,
    from: &ControlTimeSample,
    to: &ControlTimeSample,
) -> crate::denial::Result<crate::committed::ControlState> {
    crate::refcheck::validate_ref(
        &to.time_basis_ref,
        crate::refcheck::FieldLabel("coordination clock transition basis ref"),
    )?;
    ensure_time_representable(to.ticks)?;
    let mut next = state.clone();
    for lock in next.locks.values_mut() {
        lock.lease_expires_at = reanchored_expiry(LeaseReanchorInput {
            expires_at: lock.lease_expires_at,
            observed_old_ticks: from.ticks,
            new_start: to.ticks,
        })?;
    }
    for election in next.elections.values_mut() {
        election.lease_expires_at = reanchored_expiry(LeaseReanchorInput {
            expires_at: election.lease_expires_at,
            observed_old_ticks: from.ticks,
            new_start: to.ticks,
        })?;
    }
    next.time_basis_ref = to.time_basis_ref.clone();
    next.time_ticks = to.ticks;
    debug_assert_eq!(next.time_basis_ref, to.time_basis_ref);
    debug_assert_eq!(next.time_ticks, to.ticks);
    Ok(next)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LeaseReanchorInput {
    pub expires_at: u64,
    pub observed_old_ticks: u64,
    pub new_start: u64,
}

/// `new_start` plus the lease's remaining TTL at `observed_old_ticks`, saturating that TTL at zero.
pub fn reanchored_expiry(input: LeaseReanchorInput) -> crate::denial::Result<u64> {
    input
        .new_start
        .checked_add(input.expires_at.saturating_sub(input.observed_old_ticks))
        .ok_or(crate::denial::ControlError::Denied("coordination lease re-anchoring overflows clock ticks"))
}
