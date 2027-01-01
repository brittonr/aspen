use super::charter::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppendObservation {
    pub operation_id: String,
    pub subject: WitnessSubject,
    pub accepted: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InclusionObservation {
    pub subject: WitnessSubject,
    pub checkpoint_id: String,
    pub verified: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConsistencyObservation {
    pub predecessor: Option<String>,
    pub checkpoint_id: String,
    pub verified: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuorumObservation {
    pub checkpoint_id: String,
    pub witnesses: alloc::collections::BTreeSet<String>,
    pub verified: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CurrentHeadPhase {
    Reserved,
    Committed,
}

/// An authenticated independent current-head read, never mere log inclusion.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CurrentHeadObservation {
    pub subject: WitnessSubject,
    pub checkpoint_id: String,
    pub verified: bool,
    pub phase: CurrentHeadPhase,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AvailableWitnessObservation {
    pub contract: ProviderContract,
    pub append: AppendObservation,
    pub inclusion: InclusionObservation,
    pub consistency: ConsistencyObservation,
    pub checkpoint: SignedCheckpoint,
    pub quorum: QuorumObservation,
    pub current_head: CurrentHeadObservation,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WitnessObservation {
    Available(Box<AvailableWitnessObservation>),
    Unavailable {
        append_may_have_occurred: bool,
    },
    Fork {
        provider_id: String,
        checkpoint_ids: alloc::collections::BTreeSet<String>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CurrentnessInput {
    pub selected_profile: AssuranceProfile,
    pub policy: WitnessPolicy,
    pub operation_id: String,
    pub subject: WitnessSubject,
    pub local_generation: u64,
    pub retained: RetainedWitnessState,
    pub observation: Option<WitnessObservation>,
    pub now: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CurrentnessAdmission {
    pub profile: AssuranceProfile,
    pub highest: Option<HighestWitnessState>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WitnessIssue {
    BoundsExceeded,
    ProfileDowngrade,
    StaleGeneration,
    MissingHighestState,
    InvalidContract,
    ProviderSubstitution,
    DomainSubstitution,
    OperationSubstitution,
    InvalidCheckpoint,
    StaleCheckpoint,
    InvalidInclusion,
    FailedConsistency,
    InsufficientQuorum,
    Fork,
    Unavailable,
    UncertainAppend,
    MissingCurrentness,
    InvalidStage,
    AuthorityDenied,
    LocalConflict,
}
