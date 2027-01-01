use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum SchedulerChoiceKind {
    Runnable,
    MessageDelivery,
    TimerFire,
    StorageCompletion,
    ProcessLifecycle,
    FaultActivation,
}

impl SchedulerChoiceKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Runnable => "runnable",
            Self::MessageDelivery => "message-delivery",
            Self::TimerFire => "timer-fire",
            Self::StorageCompletion => "storage-completion",
            Self::ProcessLifecycle => "process-lifecycle",
            Self::FaultActivation => "fault-activation",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct EligibleChoice {
    pub kind: SchedulerChoiceKind,
    pub choice_id: String,
    pub node_id: String,
    pub generation: u64,
    pub ready_at_tick: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SchedulerChoiceRecord {
    pub position: u64,
    pub virtual_tick: u64,
    pub eligible: Vec<EligibleChoice>,
    pub selected: EligibleChoice,
    pub semantic_output_ref: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SimulationSchedulerState {
    pub next_choice_position: u64,
    pub event_count: u64,
    pub virtual_tick: u64,
    pub terminal: bool,
}

impl SimulationSchedulerState {
    /// Scheduler state before the first choice, event, or tick.
    pub const fn initial() -> Self {
        Self {
            next_choice_position: FIRST_CHOICE_POSITION,
            event_count: FIRST_EVENT_POSITION,
            virtual_tick: FIRST_VIRTUAL_TICK,
            terminal: false,
        }
    }
}

impl Default for SimulationSchedulerState {
    fn default() -> Self {
        Self::initial()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SimulationRunSummary {
    pub decision: SimulationDecision,
    pub choice_records: Vec<SchedulerChoiceRecord>,
    pub invariant_results: Vec<InvariantResult>,
    pub final_state_refs: Vec<String>,
    pub first_divergence: Option<ReplayDivergence>,
    pub resource_units: u64,
    pub virtual_ticks: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum SimulationDecision {
    Pass,
    InvariantFailed,
    Diverged,
    BoundExceeded,
    Denied,
}

impl SimulationDecision {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Pass => "pass",
            Self::InvariantFailed => "invariant-failed",
            Self::Diverged => "diverged",
            Self::BoundExceeded => "bound-exceeded",
            Self::Denied => "denied",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplayDivergence {
    pub position: u64,
    pub expected_choice_id: String,
    pub eligible_choice_ids: Vec<String>,
    pub diagnostic: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplayComparison {
    pub matches: bool,
    pub first_divergence: Option<ReplayDivergence>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShrinkResult {
    pub world: SimulatedWorldManifest,
    pub attempts: u64,
    pub removed_workload_steps: u64,
    pub failure_preserved: bool,
}

// r[impl molten.fabric_simulation.causal_exploration]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FailureFingerprint {
    pub decision: SimulationDecision,
    pub failed_invariants: Vec<String>,
    pub first_failure_sequence: Option<u64>,
    pub fingerprint_ref: String,
}
