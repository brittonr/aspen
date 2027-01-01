#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
mod issue;

pub use issue::ClosureIssue;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum SnapshotProfileKind {
    Logical,
    Opaque,
    Mixed,
}

impl SnapshotProfileKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Logical => "logical",
            Self::Opaque => "opaque",
            Self::Mixed => "mixed",
        }
    }

    pub fn parse(value: &str) -> Result<Self, super::WorldCommitReferenceError> {
        match value {
            "logical" => Ok(Self::Logical),
            "opaque" => Ok(Self::Opaque),
            "mixed" => Ok(Self::Mixed),
            _ => Err(super::WorldCommitReferenceError::UnsupportedProfileKind(value.to_string())),
        }
    }

    pub const fn required_roots(self) -> &'static [super::RootKind] {
        match self {
            Self::Logical => &LOGICAL_REQUIRED_ROOTS,
            Self::Opaque => &OPAQUE_REQUIRED_ROOTS,
            Self::Mixed => &MIXED_REQUIRED_ROOTS,
        }
    }
}

const LOGICAL_REQUIRED_ROOT_COUNT: usize = 11;
const OPAQUE_REQUIRED_ROOT_COUNT: usize = 5;
const MIXED_REQUIRED_ROOT_COUNT: usize = 12;

const LOGICAL_REQUIRED_ROOTS: [super::RootKind; LOGICAL_REQUIRED_ROOT_COUNT] = [
    super::RootKind::Artifact,
    super::RootKind::Schema,
    super::RootKind::DurableState,
    super::RootKind::Tasks,
    super::RootKind::History,
    super::RootKind::Effects,
    super::RootKind::Scheduler,
    super::RootKind::Time,
    super::RootKind::Entropy,
    super::RootKind::RuntimeProfile,
    super::RootKind::Policy,
];
const OPAQUE_REQUIRED_ROOTS: [super::RootKind; OPAQUE_REQUIRED_ROOT_COUNT] = [
    super::RootKind::Artifact,
    super::RootKind::Schema,
    super::RootKind::RuntimeProfile,
    super::RootKind::Policy,
    super::RootKind::OpaqueMachineSnapshot,
];
const MIXED_REQUIRED_ROOTS: [super::RootKind; MIXED_REQUIRED_ROOT_COUNT] = [
    super::RootKind::Artifact,
    super::RootKind::Schema,
    super::RootKind::DurableState,
    super::RootKind::Tasks,
    super::RootKind::History,
    super::RootKind::Effects,
    super::RootKind::Scheduler,
    super::RootKind::Time,
    super::RootKind::Entropy,
    super::RootKind::RuntimeProfile,
    super::RootKind::Policy,
    super::RootKind::OpaqueMachineSnapshot,
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SnapshotProfile {
    pub kind: SnapshotProfileKind,
    pub profile_ref: super::SnapshotProfileRef,
    pub cohort_ref: Option<super::SnapshotCohortRef>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompletenessClaim {
    pub required_roots: Vec<super::RootKind>,
}

impl CompletenessClaim {
    pub fn for_profile(profile: SnapshotProfileKind) -> Self {
        Self {
            required_roots: profile.required_roots().to_vec(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorldCommitCore {
    pub version: super::WorldCommitVersion,
    pub profile: SnapshotProfile,
    pub parents: Vec<super::WorldCommitRef>,
    pub roots: Vec<super::WorldRootRef>,
    pub completeness: CompletenessClaim,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorldCommitBounds {
    pub max_parents: usize,
    pub max_roots: usize,
    pub max_revision_fences: usize,
    pub max_closure_objects: usize,
}

impl Default for WorldCommitBounds {
    fn default() -> Self {
        Self {
            max_parents: super::MAX_WORLD_COMMIT_PARENTS,
            max_roots: super::MAX_WORLD_COMMIT_ROOTS,
            max_revision_fences: super::MAX_WORLD_COMMIT_REVISION_FENCES,
            max_closure_objects: super::MAX_WORLD_COMMIT_CLOSURE_OBJECTS,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RootClosureObservation {
    pub root: super::WorldRootRef,
    pub object_present: bool,
    pub identity_matches: bool,
    pub schema_matches: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParentClosureObservation {
    pub commit_ref: super::WorldCommitRef,
    pub parents: Vec<super::WorldCommitRef>,
    pub object_present: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClosureRequest {
    pub commit_ref: super::WorldCommitRef,
    pub core: WorldCommitCore,
    pub roots: Vec<RootClosureObservation>,
    pub parent_graph: Vec<ParentClosureObservation>,
    pub bounds: WorldCommitBounds,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClosureReport {
    pub commit_ref: super::WorldCommitRef,
    pub complete: bool,
    pub first_missing_root: Option<super::RootKind>,
    pub issues: Vec<ClosureIssue>,
}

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
    pub root: Option<super::WorldRootRef>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RootReplayClassification {
    pub root_kind: super::RootKind,
    pub class: RootReplayClass,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RestorePlan {
    pub commit_ref: super::WorldCommitRef,
    pub steps: Vec<RestoreStep>,
    pub replay: Vec<RootReplayClassification>,
    pub current_admission_required: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RestoreIssue {
    IncompleteClosure(Vec<ClosureIssue>),
    ClosureCommitMismatch,
    InvalidCore,
    RootUnavailable(super::RootKind),
}
