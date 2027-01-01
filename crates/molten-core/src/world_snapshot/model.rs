#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

pub const MAX_SNAPSHOT_COMPONENTS: usize = 64;
pub const MAX_COHORT_FACTS: usize = 64;
pub const MAX_CLONE_CHILDREN: usize = 32;
pub const MAX_SNAPSHOT_CANONICAL_BYTES: usize = 1_048_576;
pub const MAX_SNAPSHOT_RECEIPT_ISSUES: usize = 64;
pub const MAX_SNAPSHOT_ISSUE_BYTES: usize = 256;
pub const MAX_OVERLAY_IDENTITY_BYTES: usize = 256;

pub const SNAPSHOT_DESCRIPTOR_SCHEMA: &str = "molten.world-snapshot.descriptor.v1";
pub const SNAPSHOT_INVENTORY_SCHEMA: &str = "molten.world-snapshot.inventory.v1";
pub const SNAPSHOT_COMPATIBILITY_SCHEMA: &str = "molten.world-snapshot.compatibility.v1";
pub const SNAPSHOT_RESTORE_PLAN_SCHEMA: &str = "molten.world-snapshot.restore-plan.v1";
pub const SNAPSHOT_CLONE_PLAN_SCHEMA: &str = "molten.world-snapshot.clone-plan.v1";
pub const SNAPSHOT_RECEIPT_SCHEMA: &str = "molten.world-snapshot.receipt.v1";

// r[impl molten.world_snapshot.profiles]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum CheckpointClass {
    Logical,
    Opaque,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum CheckpointComponentKind {
    Artifact,
    Schema,
    DurableState,
    Tasks,
    History,
    Effects,
    Scheduler,
    Time,
    Entropy,
    RuntimeProfile,
    Policy,
    MachineDescriptor,
    CpuState,
    Memory,
    DeviceState,
    DiskState,
    BackendState,
}

impl CheckpointComponentKind {
    pub const fn root_kind(self) -> Option<crate::world_commit::RootKind> {
        match self {
            Self::Artifact => Some(crate::world_commit::RootKind::Artifact),
            Self::Schema => Some(crate::world_commit::RootKind::Schema),
            Self::DurableState => Some(crate::world_commit::RootKind::DurableState),
            Self::Tasks => Some(crate::world_commit::RootKind::Tasks),
            Self::History => Some(crate::world_commit::RootKind::History),
            Self::Effects => Some(crate::world_commit::RootKind::Effects),
            Self::Scheduler => Some(crate::world_commit::RootKind::Scheduler),
            Self::Time => Some(crate::world_commit::RootKind::Time),
            Self::Entropy => Some(crate::world_commit::RootKind::Entropy),
            Self::RuntimeProfile => Some(crate::world_commit::RootKind::RuntimeProfile),
            Self::Policy => Some(crate::world_commit::RootKind::Policy),
            Self::MachineDescriptor => Some(crate::world_commit::RootKind::OpaqueMachineSnapshot),
            Self::CpuState | Self::Memory | Self::DeviceState | Self::DiskState | Self::BackendState => None,
        }
    }
}

// r[impl molten.world_snapshot.logical]
pub const LOGICAL_COMPONENTS: &[CheckpointComponentKind] = &[
    CheckpointComponentKind::Artifact,
    CheckpointComponentKind::Schema,
    CheckpointComponentKind::DurableState,
    CheckpointComponentKind::Tasks,
    CheckpointComponentKind::History,
    CheckpointComponentKind::Effects,
    CheckpointComponentKind::Scheduler,
    CheckpointComponentKind::Time,
    CheckpointComponentKind::Entropy,
    CheckpointComponentKind::RuntimeProfile,
    CheckpointComponentKind::Policy,
];

pub const OPAQUE_COMPONENTS: &[CheckpointComponentKind] = &[
    CheckpointComponentKind::Artifact,
    CheckpointComponentKind::Schema,
    CheckpointComponentKind::RuntimeProfile,
    CheckpointComponentKind::Policy,
    CheckpointComponentKind::MachineDescriptor,
    CheckpointComponentKind::CpuState,
    CheckpointComponentKind::Memory,
    CheckpointComponentKind::DeviceState,
    CheckpointComponentKind::DiskState,
    CheckpointComponentKind::BackendState,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum CohortFactKind {
    Architecture,
    RuntimeBuild,
    RuntimeAbi,
    SchemaSet,
    HandlerSet,
    TaskModel,
    SchedulerProfile,
    TimeProfile,
    EntropyProfile,
    EffectProfile,
    KvmStateProfile,
    CpuFeatureInventory,
    VcpuTopology,
    DeviceInventory,
    MemoryFormat,
    DiskFormat,
    BackendProfile,
}

pub const LOGICAL_COHORT_FACTS: &[CohortFactKind] = &[
    CohortFactKind::RuntimeBuild,
    CohortFactKind::RuntimeAbi,
    CohortFactKind::SchemaSet,
    CohortFactKind::HandlerSet,
    CohortFactKind::TaskModel,
    CohortFactKind::SchedulerProfile,
    CohortFactKind::TimeProfile,
    CohortFactKind::EntropyProfile,
    CohortFactKind::EffectProfile,
];

pub const OPAQUE_COHORT_FACTS: &[CohortFactKind] = &[
    CohortFactKind::Architecture,
    CohortFactKind::RuntimeBuild,
    CohortFactKind::RuntimeAbi,
    CohortFactKind::KvmStateProfile,
    CohortFactKind::CpuFeatureInventory,
    CohortFactKind::VcpuTopology,
    CohortFactKind::DeviceInventory,
    CohortFactKind::MemoryFormat,
    CohortFactKind::DiskFormat,
    CohortFactKind::BackendProfile,
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CohortFact {
    pub kind: CohortFactKind,
    pub identity: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckpointCohort {
    pub cohort_ref: crate::world_commit::SnapshotCohortRef,
    pub facts: Vec<CohortFact>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum ComponentOwner {
    Molten,
    ChaosControl,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckpointComponent {
    pub kind: CheckpointComponentKind,
    pub identity: String,
    pub root: Option<crate::world_commit::RevisionRootRef>,
    pub owner: ComponentOwner,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckpointDescriptor {
    pub class: CheckpointClass,
    pub commit_ref: crate::world_commit::WorldCommitRef,
    pub profile_ref: crate::world_commit::SnapshotProfileRef,
    pub cohort: CheckpointCohort,
    pub components: Vec<CheckpointComponent>,
    pub contains_live_handle: bool,
    pub synchronization: Option<CheckpointSynchronization>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckpointSynchronization {
    pub logical_commit_ref: crate::world_commit::WorldCommitRef,
    pub opaque_snapshot_ref: crate::world_commit::RevisionRootRef,
    pub observation_ref: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckpointInventory {
    pub class: CheckpointClass,
    pub required: Vec<CheckpointComponentKind>,
    pub observed: Vec<CheckpointComponent>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckpointOwnership {
    pub component: CheckpointComponentKind,
    pub owner: ComponentOwner,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum CompatibilityVerdict {
    Compatible,
    Incomplete,
    Incompatible,
    Unsafe,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum CheckpointIssue {
    UnsupportedProfile,
    UnsupportedComponentKind,
    UnsupportedCohortFact,
    UnsupportedOwner,
    TooManyComponents,
    TooManyCohortFacts,
    DuplicateComponent(CheckpointComponentKind),
    MissingComponent(CheckpointComponentKind),
    UnexpectedComponent(CheckpointComponentKind),
    DuplicateCohortFact(CohortFactKind),
    MissingCohortFact(CohortFactKind),
    UnexpectedCohortFact(CohortFactKind),
    EmptyIdentity,
    WrongOwner(CheckpointComponentKind),
    MissingRoot(CheckpointComponentKind),
    WrongRootKind(CheckpointComponentKind),
    UnexpectedRoot(CheckpointComponentKind),
    LiveHandleCaptured,
    UnexpectedSynchronization,
    InvalidContentIdentity,
    InvalidOverlayIdentity,
    ReceiptBoundExceeded,
    ReceiptNonClaimsIncomplete,
    CohortIdentityMismatch,
    CohortMismatch(CohortFactKind),
    OpaqueMergeDenied,
    CurrentAdmissionDenied,
    EmptyClonePlan,
    ChildBoundExceeded,
    ParentMismatch,
    OverlayCollision,
    PartialOverlaySet,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompatibilityReport {
    pub verdict: CompatibilityVerdict,
    pub issues: Vec<CheckpointIssue>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckpointDiagnostic {
    pub issue: CheckpointIssue,
    pub component: Option<CheckpointComponentKind>,
    pub cohort_fact: Option<CohortFactKind>,
}
