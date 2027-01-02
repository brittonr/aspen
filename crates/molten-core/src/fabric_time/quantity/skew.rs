#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WallClockAnomalyPolicy {
    pub max_forward_jump_nanos: u64,
    pub max_uncertainty_nanos: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WallClockAnomalyKind {
    Stable,
    BackwardJump,
    ForwardJump,
    ExcessiveUncertainty,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WallClockAnomalyDecision {
    pub kind: WallClockAnomalyKind,
    pub previous_unix_nanos: u64,
    pub observed_unix_nanos: u64,
    pub delta_nanos: u64,
}

// r[impl molten.fabric_time.time_domains]
pub fn classify_wall_clock_observation(
    previous: &super::WallClockObservation,
    observed: &super::WallClockObservation,
    policy: WallClockAnomalyPolicy,
) -> Result<WallClockAnomalyDecision, super::TimeArithmeticError> {
    if previous.profile_ref != observed.profile_ref {
        return Err(super::TimeArithmeticError::ProfileMismatch {
            expected: previous.profile_ref.clone(),
            actual: observed.profile_ref.clone(),
        });
    }
    if observed.observation_sequence <= previous.observation_sequence {
        return Err(super::TimeArithmeticError::NonIncreasingSequence);
    }
    let (kind, delta_nanos) = if observed.uncertainty_nanos > policy.max_uncertainty_nanos {
        (WallClockAnomalyKind::ExcessiveUncertainty, observed.unix_nanos.abs_diff(previous.unix_nanos))
    } else if observed.unix_nanos < previous.unix_nanos {
        (WallClockAnomalyKind::BackwardJump, previous.unix_nanos.saturating_sub(observed.unix_nanos))
    } else {
        let delta = observed.unix_nanos.saturating_sub(previous.unix_nanos);
        if delta > policy.max_forward_jump_nanos {
            (WallClockAnomalyKind::ForwardJump, delta)
        } else {
            (WallClockAnomalyKind::Stable, delta)
        }
    };
    debug_assert_eq!(previous.profile_ref, observed.profile_ref);
    debug_assert!(observed.observation_sequence > previous.observation_sequence);
    Ok(WallClockAnomalyDecision {
        kind,
        previous_unix_nanos: previous.unix_nanos,
        observed_unix_nanos: observed.unix_nanos,
        delta_nanos,
    })
}
