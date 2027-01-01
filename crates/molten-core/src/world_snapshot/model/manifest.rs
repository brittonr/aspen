use super::schemas::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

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
