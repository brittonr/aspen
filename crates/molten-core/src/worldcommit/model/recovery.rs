#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum RootReplayClass {
    VerifyOnly,
    ReplayLogicalState,
    HistoricalEvidenceOnly,
    RestoreOpaqueState,
}

impl RootReplayClass {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::VerifyOnly => "verify-only",
            Self::ReplayLogicalState => "replay-logical-state",
            Self::HistoricalEvidenceOnly => "historical-evidence-only",
            Self::RestoreOpaqueState => "restore-opaque-state",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum RestoreStepKind {
    VerifySchema,
    MaterializeArtifacts,
    AdmitPolicy,
    AdmitRuntimeProfile,
    RestoreDurableState,
    RestoreHistory,
    RestoreTasks,
    RestoreScheduler,
    RestoreTime,
    RestoreEntropy,
    RestoreEffects,
    RecordAuthorityObservation,
    RestoreOpaqueMachineSnapshot,
    RecheckCurrentAdmission,
    ActivateRuntime,
}

impl RestoreStepKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::VerifySchema => "verify-schema",
            Self::MaterializeArtifacts => "materialize-artifacts",
            Self::AdmitPolicy => "admit-policy",
            Self::AdmitRuntimeProfile => "admit-runtime-profile",
            Self::RestoreDurableState => "restore-durable-state",
            Self::RestoreHistory => "restore-history",
            Self::RestoreTasks => "restore-tasks",
            Self::RestoreScheduler => "restore-scheduler",
            Self::RestoreTime => "restore-time",
            Self::RestoreEntropy => "restore-entropy",
            Self::RestoreEffects => "restore-effects",
            Self::RecordAuthorityObservation => "record-authority-observation",
            Self::RestoreOpaqueMachineSnapshot => "restore-opaque-machine-snapshot",
            Self::RecheckCurrentAdmission => "recheck-current-admission",
            Self::ActivateRuntime => "activate-runtime",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RestoreStep {
    pub kind: RestoreStepKind,
    pub root: Option<super::super::RevisionRootRef>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RootReplayClassification {
    pub root_kind: super::super::RootKind,
    pub class: RootReplayClass,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RestorePlan {
    pub commit_ref: super::super::WorldCommitRef,
    pub steps: Vec<RestoreStep>,
    pub replay: Vec<RootReplayClassification>,
    pub current_admission_required: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RestoreIssue {
    IncompleteClosure(Vec<super::ClosureError>),
    ClosureCommitMismatch,
    InvalidCore,
    RootUnavailable(super::super::RootKind),
}
