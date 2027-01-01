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
