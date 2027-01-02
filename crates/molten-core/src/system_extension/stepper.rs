/// The outcome of one admitted lifecycle step.
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
type Planned = Result<super::LifecycleState, Vec<super::LifecycleIssue>>;

// r[impl molten.system_extension.lifecycle]
// r[impl molten.system_extension.incarnation_fencing]
pub fn plan_lifecycle_transition(
    state: &super::LifecycleState,
    event: &super::LifecycleEvent,
    usage: super::ResourceUsage,
    max_restart_attempts: u64,
) -> Result<super::LifecycleState, Vec<super::LifecycleIssue>> {
    let issues = super::governance::stages::validate_event_shape(state, event);
    if !issues.is_empty() {
        return Err(issues);
    }

    let planned = startup_step(state, event)
        .map(Ok)
        .or_else(|| steady_step(state, event, usage))
        .or_else(|| failure_step(state, event, max_restart_attempts));
    match planned {
        Some(planned) => planned,
        None => Err(vec![super::LifecycleIssue::IllegalTransition {
            phase: state.phase,
            event: event.kind,
        }]),
    }
}

/// Install, admission, initialization, and start steps; none of them can fail.
fn startup_step(state: &super::LifecycleState, event: &super::LifecycleEvent) -> Option<super::LifecycleState> {
    let next = match (state.phase, event.kind) {
        (super::LifecyclePhase::Absent, super::LifecycleEventKind::Install) => super::LifecycleState {
            generation: event.generation,
            incarnation: super::Incarnation::new(0),
            phase: super::LifecyclePhase::Installed,
            restart_attempts: 0,
            health: super::HealthState::Stopped,
            checkpoint_ref: None,
        },
        (super::LifecyclePhase::Installed, super::LifecycleEventKind::Admit) => {
            with_phase(state, super::LifecyclePhase::Admitted)
        }
        (super::LifecyclePhase::Admitted, super::LifecycleEventKind::BeginInitialize) => super::LifecycleState {
            health: super::HealthState::Starting,
            phase: super::LifecyclePhase::Initializing,
            ..state.clone()
        },
        (super::LifecyclePhase::Initializing, super::LifecycleEventKind::InitializeSucceeded) => {
            with_phase(state, super::LifecyclePhase::Initialized)
        }
        (
            super::LifecyclePhase::Initialized | super::LifecyclePhase::Restarting,
            super::LifecycleEventKind::BeginStart,
        ) => super::LifecycleState {
            phase: super::LifecyclePhase::Starting,
            health: super::HealthState::Starting,
            ..state.clone()
        },
        (super::LifecyclePhase::Starting, super::LifecycleEventKind::StartSucceeded) => super::LifecycleState {
            phase: super::LifecyclePhase::Running,
            health: super::HealthState::Healthy,
            ..state.clone()
        },
        _ => return None,
    };
    debug_assert_ne!(next.phase, state.phase);
    debug_assert_eq!(next.incarnation, state.incarnation);
    Some(next)
}

/// Checkpoint, recovery, drain, upgrade, rollback, shutdown, and removal completions.
fn steady_step(
    state: &super::LifecycleState,
    event: &super::LifecycleEvent,
    usage: super::ResourceUsage,
) -> Option<Planned> {
    let next = match (state.phase, event.kind) {
        (
            super::LifecyclePhase::Running | super::LifecyclePhase::Drained,
            super::LifecycleEventKind::BeginCheckpoint,
        ) => with_phase(state, super::LifecyclePhase::Checkpointing),
        (super::LifecyclePhase::Checkpointing, super::LifecycleEventKind::CheckpointSucceeded) => {
            super::LifecycleState {
                phase: super::LifecyclePhase::Running,
                checkpoint_ref: event.checkpoint_ref.clone(),
                ..state.clone()
            }
        }
        (super::LifecyclePhase::Recovering, super::LifecycleEventKind::RecoverySucceeded) => super::LifecycleState {
            phase: super::LifecyclePhase::Running,
            health: super::HealthState::Healthy,
            checkpoint_ref: event.checkpoint_ref.clone().or_else(|| state.checkpoint_ref.clone()),
            ..state.clone()
        },
        (super::LifecyclePhase::Running, super::LifecycleEventKind::BeginDrain) => {
            with_phase(state, super::LifecyclePhase::Draining)
        }
        (super::LifecyclePhase::Draining, super::LifecycleEventKind::DrainSucceeded) if usage.is_idle() => {
            with_phase(state, super::LifecyclePhase::Drained)
        }
        (super::LifecyclePhase::Draining, super::LifecycleEventKind::DrainSucceeded) => {
            return Some(Err(vec![super::LifecycleIssue::ResourcesNotDrained(usage)]));
        }
        (super::LifecyclePhase::Upgrading, super::LifecycleEventKind::UpgradeSucceeded)
        | (super::LifecyclePhase::RollingBack, super::LifecycleEventKind::RollbackSucceeded) => super::LifecycleState {
            phase: super::LifecyclePhase::Running,
            health: super::HealthState::Healthy,
            ..state.clone()
        },
        _ => return shutdown_step(state, event, usage),
    };
    debug_assert_ne!(next.phase, state.phase);
    debug_assert_eq!(next.generation, state.generation);
    Some(Ok(next))
}

/// Shutdown and removal steps.
fn shutdown_step(
    state: &super::LifecycleState,
    event: &super::LifecycleEvent,
    usage: super::ResourceUsage,
) -> Option<Planned> {
    let next = match (state.phase, event.kind) {
        (
            super::LifecyclePhase::Admitted
            | super::LifecyclePhase::Initialized
            | super::LifecyclePhase::Running
            | super::LifecyclePhase::Drained
            | super::LifecyclePhase::Failed
            | super::LifecyclePhase::Quarantined,
            super::LifecycleEventKind::BeginShutdown,
        ) => with_phase(state, super::LifecyclePhase::ShuttingDown),
        (super::LifecyclePhase::ShuttingDown, super::LifecycleEventKind::ShutdownSucceeded) if usage.is_idle() => {
            super::LifecycleState {
                phase: super::LifecyclePhase::Stopped,
                health: super::HealthState::Stopped,
                ..state.clone()
            }
        }
        (super::LifecyclePhase::ShuttingDown, super::LifecycleEventKind::ShutdownSucceeded) => {
            return Some(Err(vec![super::LifecycleIssue::ResourcesNotDrained(usage)]));
        }
        (super::LifecyclePhase::Stopped, super::LifecycleEventKind::Remove) => {
            with_phase(state, super::LifecyclePhase::Removed)
        }
        _ => return None,
    };
    debug_assert_ne!(next.phase, state.phase);
    debug_assert_eq!(next.generation, state.generation);
    Some(Ok(next))
}

/// Failure, recovery, restart, upgrade, and rollback entries.
fn failure_step(
    state: &super::LifecycleState,
    event: &super::LifecycleEvent,
    max_restart_attempts: u64,
) -> Option<Planned> {
    let planned = match (state.phase, event.kind) {
        (super::LifecyclePhase::Checkpointing, super::LifecycleEventKind::CheckpointFailed)
        | (super::LifecyclePhase::Recovering, super::LifecycleEventKind::RecoveryFailed)
        | (super::LifecyclePhase::Upgrading, super::LifecycleEventKind::UpgradeFailed)
        | (super::LifecyclePhase::RollingBack, super::LifecycleEventKind::RollbackFailed)
        | (
            super::LifecyclePhase::Initializing
            | super::LifecyclePhase::Initialized
            | super::LifecyclePhase::Starting
            | super::LifecyclePhase::Running
            | super::LifecyclePhase::Checkpointing
            | super::LifecyclePhase::Recovering
            | super::LifecyclePhase::Draining
            | super::LifecyclePhase::Drained
            | super::LifecyclePhase::Restarting
            | super::LifecyclePhase::Upgrading
            | super::LifecyclePhase::RollingBack
            | super::LifecyclePhase::ShuttingDown,
            super::LifecycleEventKind::Failure,
        ) => event
            .failure_class
            .ok_or_else(|| vec![super::LifecycleIssue::MissingFailureClass])
            .map(|failure| failed_state(state, failure, max_restart_attempts)),
        (
            super::LifecyclePhase::Admitted | super::LifecyclePhase::Failed | super::LifecyclePhase::Restarting,
            super::LifecycleEventKind::BeginRecovery,
        ) => recovering_state(state),
        (super::LifecyclePhase::Failed, super::LifecycleEventKind::BeginRestart) => {
            restarting_state(state, max_restart_attempts)
        }
        (super::LifecyclePhase::Running | super::LifecyclePhase::Drained, super::LifecycleEventKind::BeginUpgrade) => {
            generated_state(state, event, super::LifecyclePhase::Upgrading)
        }
        (
            super::LifecyclePhase::Running
            | super::LifecyclePhase::Drained
            | super::LifecyclePhase::Failed
            | super::LifecyclePhase::Quarantined,
            super::LifecycleEventKind::BeginRollback,
        ) => generated_state(state, event, super::LifecyclePhase::RollingBack),
        _ => return None,
    };
    debug_assert_ne!(state.phase, super::LifecyclePhase::Absent);
    debug_assert_ne!(state.phase, super::LifecyclePhase::Removed);
    Some(planned)
}

fn with_phase(state: &super::LifecycleState, phase: super::LifecyclePhase) -> super::LifecycleState {
    super::LifecycleState { phase, ..state.clone() }
}

fn failed_state(
    state: &super::LifecycleState,
    failure: super::FailureClass,
    max_restart_attempts: u64,
) -> super::LifecycleState {
    match super::plan_supervision(failure, super::RestartBudget {
        restart_attempts: state.restart_attempts,
        max_restart_attempts,
    }) {
        super::SupervisionDecision::Restart => super::LifecycleState {
            phase: super::LifecyclePhase::Failed,
            health: super::HealthState::Failed,
            ..state.clone()
        },
        super::SupervisionDecision::Quarantine => super::LifecycleState {
            phase: super::LifecyclePhase::Quarantined,
            health: super::HealthState::Quarantined,
            ..state.clone()
        },
    }
}

fn recovering_state(state: &super::LifecycleState) -> Planned {
    let incarnation =
        state.incarnation.checked_add(1).ok_or_else(|| vec![super::LifecycleIssue::IncarnationOverflow])?;
    Ok(super::LifecycleState {
        phase: super::LifecyclePhase::Recovering,
        incarnation,
        ..state.clone()
    })
}

fn restarting_state(state: &super::LifecycleState, max_restart_attempts: u64) -> Planned {
    if super::plan_supervision(super::FailureClass::Retryable, super::RestartBudget {
        restart_attempts: state.restart_attempts,
        max_restart_attempts,
    }) == super::SupervisionDecision::Quarantine
    {
        return Err(vec![super::LifecycleIssue::RestartBudgetExhausted]);
    }
    let restart_attempts = state
        .restart_attempts
        .checked_add(1)
        .ok_or_else(|| vec![super::LifecycleIssue::RestartBudgetExhausted])?;
    let incarnation =
        state.incarnation.checked_add(1).ok_or_else(|| vec![super::LifecycleIssue::IncarnationOverflow])?;
    debug_assert!(restart_attempts > state.restart_attempts);
    debug_assert!(incarnation > state.incarnation);
    Ok(super::LifecycleState {
        phase: super::LifecyclePhase::Restarting,
        health: super::HealthState::Starting,
        restart_attempts,
        incarnation,
        ..state.clone()
    })
}

fn generated_state(
    state: &super::LifecycleState,
    event: &super::LifecycleEvent,
    phase: super::LifecyclePhase,
) -> Planned {
    let generation = event.next_generation.ok_or_else(|| vec![super::LifecycleIssue::MissingNextGeneration])?;
    Ok(super::LifecycleState {
        generation,
        phase,
        health: super::HealthState::Starting,
        ..state.clone()
    })
}
