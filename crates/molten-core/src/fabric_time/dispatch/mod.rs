#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
pub mod capacity;
mod guards;
mod ranking;
mod staging;
mod upkeep;

pub use ranking::*;
pub use staging::*;
pub use upkeep::*;

mod rules {
    #[cfg(not(any(feature = "std", test)))]
    #[allow(unused_imports)]
    use crate::no_std_prelude::*;
    #[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
    pub struct RunnableKey {
        pub service_id: String,
        pub generation: u64,
        pub runnable_id: String,
        pub occurrence_sequence: u64,
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum RunnablePhase {
        Ready,
        Running,
        Blocked,
        Completed,
        Cancelled,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct RunnableState {
        pub key: RunnableKey,
        pub priority: i32,
        pub enqueue_sequence: u64,
        pub wait_turns: u64,
        pub phase: RunnablePhase,
        pub terminal_sequence: Option<u64>,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct SchedulerState {
        pub profile_ref: String,
        pub generation: u64,
        pub next_enqueue_sequence: u64,
        pub choice_sequence: u64,
        pub terminal_retention_cap: u64,
        pub highest_occurrence_sequence: u64,
        pub next_terminal_sequence: u64,
        pub runnables: Vec<Option<RunnableState>>,
    }

    impl SchedulerState {
        /// Propose fresh issuance; only an admitted Wake advances the fence.
        pub fn next_occurrence_sequence(&self) -> Result<u64, super::SchedulerError> {
            self.highest_occurrence_sequence.checked_add(1).ok_or(super::SchedulerError::Overflow)
        }
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    #[octet::sealed_enum]
    pub enum SchedulerOrdering {
        Fifo,
        PriorityThenFifo,
    }

    impl SchedulerOrdering {
        pub const fn as_str(self) -> &'static str {
            match self {
                Self::Fifo => "fifo",
                Self::PriorityThenFifo => "priority-then-fifo",
            }
        }
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    #[octet::sealed_enum]
    pub enum SchedulerReplayPolicy {
        Deterministic,
        RecordedChoiceRequired,
    }

    impl SchedulerReplayPolicy {
        pub const fn as_str(self) -> &'static str {
            match self {
                Self::Deterministic => "deterministic",
                Self::RecordedChoiceRequired => "recorded-choice-required",
            }
        }
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    #[octet::sealed_enum]
    pub enum SchedulerOverloadPolicy {
        Reject,
        Backpressure,
    }

    impl SchedulerOverloadPolicy {
        pub const fn as_str(self) -> &'static str {
            match self {
                Self::Reject => "reject",
                Self::Backpressure => "backpressure",
            }
        }
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct SchedulerPolicy {
        pub ordering: SchedulerOrdering,
        pub replay: SchedulerReplayPolicy,
        pub overload: SchedulerOverloadPolicy,
    }
}
mod commands {
    use super::*;
    #[cfg(not(any(feature = "std", test)))]
    #[allow(unused_imports)]
    use crate::no_std_prelude::*;
    #[derive(Debug, Clone, PartialEq, Eq)]
    #[octet::sealed_enum]
    pub enum SchedulerCommand {
        Wake { key: RunnableKey, priority: i32 },
        Yield { key: RunnableKey },
        Block { key: RunnableKey },
        Complete { key: RunnableKey },
        Cancel { key: RunnableKey },
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum SchedulerAction {
        Woken,
        Yielded,
        Blocked,
        Completed,
        Cancelled,
        RejectedOverload,
        Backpressure,
        DiscardedStaleGeneration,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct SchedulerTransition {
        pub next: SchedulerState,
        pub action: SchedulerAction,
        pub runnable: RunnableKey,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct SchedulerSelection {
        pub next: SchedulerState,
        pub selected: RunnableKey,
        pub choice_sequence: u64,
        pub eligible_count: u64,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct ReplayChoiceMismatch {
        pub expected: RunnableKey,
        pub actual: RunnableKey,
    }
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SchedulerError {
    MalformedServiceId(String),
    MalformedRunnableId(String),
    ZeroGeneration,
    ZeroOccurrenceSequence,
    StaleOccurrence {
        highest: u64,
        actual: u64,
    },
    ProfileMismatch,
    PolicyMismatch {
        expected: SchedulerPolicy,
        actual: SchedulerPolicy,
    },
    StaleGeneration {
        expected: u64,
        actual: u64,
    },
    DuplicateRunnable(RunnableKey),
    UnknownRunnable(RunnableKey),
    InvalidPhase {
        key: RunnableKey,
        expected: RunnablePhase,
        actual: RunnablePhase,
    },
    NoReadyRunnable,
    ConcurrencyLimitExceeded {
        running: u64,
        maximum: u64,
    },
    ReplayChoiceRequired,
    UnexpectedReplayChoice(Box<ReplayChoiceMismatch>),
    FairnessBoundExceeded {
        key: RunnableKey,
        wait_turns: u64,
        maximum: u64,
    },
    Overflow,
}

pub fn new_scheduler_state(profile: &super::AdmittedTimeProfile, generation: u64) -> SchedulerState {
    SchedulerState {
        profile_ref: profile.profile_ref.clone(),
        generation,
        next_enqueue_sequence: 0,
        choice_sequence: 0,
        terminal_retention_cap: profile.max_runnables,
        highest_occurrence_sequence: 0,
        next_terminal_sequence: 0,
        runnables: Vec::new(),
    }
}

// r[impl molten.fabric_time.scheduler]
pub fn apply_scheduler_command(
    profile: &super::AdmittedTimeProfile,
    policy: SchedulerPolicy,
    state: &SchedulerState,
    active_generation: u64,
    command: &SchedulerCommand,
) -> Result<SchedulerTransition, SchedulerError> {
    let decision = preview_scheduler_command(profile, policy, state, active_generation, command)?;
    let mut next = state.clone();
    let action = decision.apply(&mut next, command.clone());
    Ok(SchedulerTransition {
        next,
        action,
        runnable: guards::command_key(command).clone(),
    })
}

pub fn choose_runnable(
    profile: &super::AdmittedTimeProfile,
    policy: SchedulerPolicy,
    state: &SchedulerState,
    active_generation: u64,
    recorded_choice: Option<&RunnableKey>,
) -> Result<SchedulerSelection, SchedulerError> {
    let decision = preview_runnable_choice(profile, state, ChoiceInput {
        policy,
        active_generation,
        recorded_choice,
        ready_indices: None,
    })?;
    let selected = state.runnables[decision.index].as_ref().ok_or(SchedulerError::NoReadyRunnable)?.key.clone();
    let choice_sequence = decision.choice_sequence;
    let eligible_count = decision.eligible_count;
    let mut next = state.clone();
    decision.apply(&mut next);
    Ok(SchedulerSelection {
        next,
        selected,
        choice_sequence,
        eligible_count,
    })
}

pub fn validate_runnable_key(key: &RunnableKey) -> Result<(), SchedulerError> {
    if !super::valid_time_id(&key.service_id) {
        return Err(SchedulerError::MalformedServiceId(key.service_id.clone()));
    }
    if !super::valid_time_id(&key.runnable_id) {
        return Err(SchedulerError::MalformedRunnableId(key.runnable_id.clone()));
    }
    if key.generation == 0 {
        return Err(SchedulerError::ZeroGeneration);
    }
    if key.occurrence_sequence == 0 {
        return Err(SchedulerError::ZeroOccurrenceSequence);
    }
    Ok(())
}

pub use commands::*;
pub use rules::*;
