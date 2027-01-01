/// The phase a completed task reports. A task that completes successfully
/// stops; it does not consume restart budget.
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
pub const TASK_COMPLETED_PHASE: &str = "stopped";

/// The event a task facade presents to complete its work.
pub const TASK_COMPLETE_EVENT: &str = "complete";

/// Whether a facade profile admits a phase table at all.
pub const fn facade_uses_phase_table(profile: super::FacadeProfile) -> bool {
    matches!(profile, super::FacadeProfile::StateMachine)
}

/// Whether a facade profile ends in a completed, stopped state.
pub const fn facade_completes(profile: super::FacadeProfile) -> bool {
    matches!(profile, super::FacadeProfile::Task)
}

/// Whether a facade profile postpones events instead of rejecting them.
pub const fn facade_postpones(profile: super::FacadeProfile) -> bool {
    matches!(profile, super::FacadeProfile::StateMachine)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum TurnCompletion {
    InProgress,
    Completed,
}

/// The task completion decision for one admitted turn.
///
/// A successful completion moves the task to the stopped phase without
/// consuming the restart budget, and any further event is rejected because the
/// task is already complete.
pub fn task_completion_decision(
    facade: &super::AdmittedFacadeManifest,
    completion: TurnCompletion,
) -> Option<&'static str> {
    if facade.profile != super::FacadeProfile::Task {
        return None;
    }
    match completion {
        TurnCompletion::Completed => Some(TASK_COMPLETED_PHASE),
        TurnCompletion::InProgress => None,
    }
}

/// The lifecycle events that stop a completed task.
///
/// A task that completes successfully maps to the existing stopped transition.
/// It is not a failure, so it consumes no restart budget.
pub fn task_completion_events(state: &super::FacadeRuntimeState) -> Vec<super::super::LifecycleEvent> {
    vec![
        super::super::LifecycleEvent::simple(
            super::super::LifecycleEventKind::BeginShutdown,
            state.generation,
            state.incarnation,
        ),
        super::super::LifecycleEvent::simple(
            super::super::LifecycleEventKind::ShutdownSucceeded,
            state.generation,
            state.incarnation,
        ),
    ]
}
