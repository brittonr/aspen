#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaybackBlueprintRequest {
    pub trace: super::trace::PlaybackTransitionTrail,
    pub capsule: super::capsule::PlaybackPod,
    pub commits: Vec<super::capsule::PlaybackCommitClosure>,
    pub additional_requirements: Vec<super::capsule::PlaybackClosureRequirement>,
    pub supported_profile_refs: Vec<String>,
    pub bounds: super::trace::PlaybackBounds,
    /// The source inventory, observation ledger, and detached diagnostics.
    pub boundary: crate::world_replay::PlaybackSightingEdge,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum PlaybackOperationKind {
    MaterializeMember,
    AdmitObservationBoundary,
    RestoreLogicalProfile,
    RestoreOpaqueProfile,
    RecheckCurrentAdmission,
    ExecuteTransition,
    CaptureSuccessor,
    CompareSuccessor,
    PublishReceipt,
}

impl PlaybackOperationKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::MaterializeMember => "materialize-member",
            Self::AdmitObservationBoundary => "admit-observation-boundary",
            Self::RestoreLogicalProfile => "restore-logical-profile",
            Self::RestoreOpaqueProfile => "restore-opaque-profile",
            Self::RecheckCurrentAdmission => "recheck-current-admission",
            Self::ExecuteTransition => "execute-transition",
            Self::CaptureSuccessor => "capture-successor",
            Self::CompareSuccessor => "compare-successor",
            Self::PublishReceipt => "publish-receipt",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaybackOperation {
    pub kind: PlaybackOperationKind,
    pub position: Option<u64>,
    pub subject_ref: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaybackBlueprint {
    pub schema: String,
    pub plan_ref: String,
    pub trace_ref: String,
    pub capsule_ref: String,
    pub profile: super::trace::PlaybackProfile,
    /// The admitted source inventory and observation ledger.
    pub inventory_ref: String,
    pub ledger_ref: String,
    pub operations: Vec<PlaybackOperation>,
    pub current_admission_required: bool,
    pub non_claims: Vec<String>,
}
