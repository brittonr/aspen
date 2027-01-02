#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

const MAX_COMPLETION_ISSUES: usize = 11;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum RunnerStageState {
    Admitted,
    Queued,
    Started,
    Exited,
    TimedOut,
    Cancelled,
    FailedBeforeStart,
    FailedAfterStart,
    TeardownIncomplete,
    Unknown,
}

impl RunnerStageState {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Admitted => "admitted",
            Self::Queued => "queued",
            Self::Started => "started",
            Self::Exited => "exited",
            Self::TimedOut => "timed-out",
            Self::Cancelled => "cancelled",
            Self::FailedBeforeStart => "failed-before-start",
            Self::FailedAfterStart => "failed-after-start",
            Self::TeardownIncomplete => "teardown-incomplete",
            Self::Unknown => "unknown",
        }
    }

    #[must_use]
    pub const fn is_terminal(self) -> bool {
        matches!(
            self,
            Self::Exited
                | Self::TimedOut
                | Self::Cancelled
                | Self::FailedBeforeStart
                | Self::FailedAfterStart
                | Self::TeardownIncomplete
                | Self::Unknown
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunnerStageEvent {
    Queue,
    Start,
    Exit,
    Timeout,
    Cancel,
    FailBeforeStart,
    FailAfterStart,
    TeardownIncomplete,
    LoseDefinitiveObservation,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RunnerStageTransition {
    pub previous: RunnerStageState,
    pub event: RunnerStageEvent,
    pub next: RunnerStageState,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunnerStageIssue {
    InvalidTransition {
        state: RunnerStageState,
        event: RunnerStageEvent,
    },
}

// r[impl molten.fabric_execution.lifecycle]
pub fn plan_runner_stage_transition(
    state: RunnerStageState,
    event: RunnerStageEvent,
) -> Result<RunnerStageTransition, RunnerStageIssue> {
    let next = match (state, event) {
        (RunnerStageState::Admitted, RunnerStageEvent::Queue) => RunnerStageState::Queued,
        (RunnerStageState::Admitted | RunnerStageState::Queued, RunnerStageEvent::Start) => RunnerStageState::Started,
        (RunnerStageState::Admitted | RunnerStageState::Queued, RunnerStageEvent::FailBeforeStart) => {
            RunnerStageState::FailedBeforeStart
        }
        (RunnerStageState::Started, RunnerStageEvent::Exit) => RunnerStageState::Exited,
        (RunnerStageState::Started, RunnerStageEvent::Timeout) => RunnerStageState::TimedOut,
        (RunnerStageState::Started, RunnerStageEvent::Cancel) => RunnerStageState::Cancelled,
        (RunnerStageState::Started, RunnerStageEvent::FailAfterStart) => RunnerStageState::FailedAfterStart,
        (RunnerStageState::Started, RunnerStageEvent::TeardownIncomplete) => RunnerStageState::TeardownIncomplete,
        (
            RunnerStageState::Started | RunnerStageState::FailedAfterStart | RunnerStageState::TeardownIncomplete,
            RunnerStageEvent::LoseDefinitiveObservation,
        ) => RunnerStageState::Unknown,
        _ => return Err(RunnerStageIssue::InvalidTransition { state, event }),
    };
    debug_assert_ne!(state, next);
    debug_assert!(next != RunnerStageState::Admitted);
    Ok(RunnerStageTransition {
        previous: state,
        event,
        next,
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunnerCompletionIssue {
    StaleGeneration { actual: u64, active: u64 },
    IdentityMismatch(&'static str),
    NonTerminalState(RunnerStageState),
}

// r[impl molten.fabric_execution.generation]
pub fn admit_runner_completion(
    expected: &super::RunnerIdentity,
    observed: &super::RunnerIdentity,
    observed_state: RunnerStageState,
    active_generation: u64,
) -> Result<(), Vec<RunnerCompletionIssue>> {
    let mut issues = Vec::with_capacity(MAX_COMPLETION_ISSUES);
    if observed.generation != active_generation {
        issues.push(RunnerCompletionIssue::StaleGeneration {
            actual: observed.generation,
            active: active_generation,
        });
    }
    for (field, matches) in [
        ("extension-id", observed.extension_id == expected.extension_id),
        ("service-id", observed.service_id == expected.service_id),
        ("generation", observed.generation == expected.generation),
        ("callback-ref", observed.callback_ref == expected.callback_ref),
        ("effect-ref", observed.effect_ref == expected.effect_ref),
        ("operation-ref", observed.operation_ref == expected.operation_ref),
        ("executable-identity-ref", observed.executable_identity_ref == expected.executable_identity_ref),
        ("profile-ref", observed.profile_ref == expected.profile_ref),
        ("idempotency-ref", observed.idempotency_ref == expected.idempotency_ref),
    ] {
        if !matches {
            issues.push(RunnerCompletionIssue::IdentityMismatch(field));
        }
    }
    if !observed_state.is_terminal() {
        issues.push(RunnerCompletionIssue::NonTerminalState(observed_state));
    }
    debug_assert!(issues.len() <= MAX_COMPLETION_ISSUES);
    debug_assert!(!issues.is_empty() || observed_state.is_terminal());
    if issues.is_empty() { Ok(()) } else { Err(issues) }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunnerRecoveryFacts {
    pub identity: super::RunnerIdentity,
    pub active_generation: u64,
    pub intent_committed: bool,
    pub start_observed: bool,
    pub terminal_observed: bool,
    pub teardown_observed: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunnerRecoveryDecision {
    NoCommittedIntent,
    DefiniteNotStarted,
    Terminal,
    UnknownRequiresReconciliation,
    Stale,
}

// r[impl molten.fabric_execution.uncertainty]
pub fn classify_runner_recovery(facts: &RunnerRecoveryFacts) -> RunnerRecoveryDecision {
    if facts.identity.generation != facts.active_generation {
        return RunnerRecoveryDecision::Stale;
    }
    if !facts.intent_committed {
        return RunnerRecoveryDecision::NoCommittedIntent;
    }
    if !facts.start_observed {
        return RunnerRecoveryDecision::DefiniteNotStarted;
    }
    if facts.terminal_observed && facts.teardown_observed {
        return RunnerRecoveryDecision::Terminal;
    }
    RunnerRecoveryDecision::UnknownRequiresReconciliation
}
