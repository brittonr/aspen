//! Shared admission guards for scheduler commands and choices.

// r[impl molten.audit_f10.shared_admission]
// r[impl molten.audit_f09.queue]
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
pub(super) fn ready_overload_action(
    profile: &super::super::AdmittedTimeProfile,
    policy: super::SchedulerPolicy,
    state: &super::SchedulerState,
    counts_as_new_work: bool,
) -> Result<Option<super::SchedulerAction>, super::SchedulerError> {
    let queued = count_phase(state, super::RunnablePhase::Ready)?;
    if queued >= profile.max_scheduler_queue_depth {
        return Ok(Some(overload_action(policy)));
    }
    if !counts_as_new_work {
        return Ok(None);
    }
    let active = u64::try_from(
        state
            .runnables
            .iter()
            .flatten()
            .filter(|runnable| {
                !matches!(runnable.phase, super::RunnablePhase::Completed | super::RunnablePhase::Cancelled)
            })
            .count(),
    )
    .map_err(|_| super::SchedulerError::Overflow)?;
    if active >= profile.max_runnables {
        return Ok(Some(overload_action(policy)));
    }
    debug_assert!(queued < profile.max_scheduler_queue_depth);
    debug_assert!(active < profile.max_runnables);
    Ok(None)
}

pub(super) fn overload_action(policy: super::SchedulerPolicy) -> super::SchedulerAction {
    match policy.overload {
        super::SchedulerOverloadPolicy::Reject => super::SchedulerAction::RejectedOverload,
        super::SchedulerOverloadPolicy::Backpressure => super::SchedulerAction::Backpressure,
    }
}

pub(super) fn validate_scheduler_policy(
    profile: &super::super::AdmittedTimeProfile,
    actual: super::SchedulerPolicy,
) -> Result<(), super::SchedulerError> {
    if profile.scheduler_policy != actual {
        return Err(super::SchedulerError::PolicyMismatch {
            expected: profile.scheduler_policy,
            actual,
        });
    }
    Ok(())
}

pub(super) fn validate_scheduler_state(
    profile: &super::super::AdmittedTimeProfile,
    state: &super::SchedulerState,
    active_generation: u64,
) -> Result<(), super::SchedulerError> {
    if state.profile_ref != profile.profile_ref {
        return Err(super::SchedulerError::ProfileMismatch);
    }
    if state.generation != active_generation {
        return Err(super::SchedulerError::StaleGeneration {
            expected: active_generation,
            actual: state.generation,
        });
    }
    if state.terminal_retention_cap != profile.max_runnables {
        return Err(super::SchedulerError::ProfileMismatch);
    }
    let physical_bound = profile.max_runnables.checked_mul(2).ok_or(super::SchedulerError::Overflow)?;
    if u64::try_from(state.runnables.len()).map_err(|_| super::SchedulerError::Overflow)? > physical_bound {
        return Err(super::SchedulerError::Overflow);
    }
    Ok(())
}

pub(super) fn command_key(command: &super::SchedulerCommand) -> &super::RunnableKey {
    match command {
        super::SchedulerCommand::Wake { key, .. }
        | super::SchedulerCommand::Yield { key }
        | super::SchedulerCommand::Block { key }
        | super::SchedulerCommand::Complete { key }
        | super::SchedulerCommand::Cancel { key } => key,
    }
}

pub(super) fn count_phase(
    state: &super::SchedulerState,
    phase: super::RunnablePhase,
) -> Result<u64, super::SchedulerError> {
    u64::try_from(state.runnables.iter().flatten().filter(|runnable| runnable.phase == phase).count())
        .map_err(|_| super::SchedulerError::Overflow)
}
