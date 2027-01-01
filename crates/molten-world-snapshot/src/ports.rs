#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckpointMaterializationObservation {
    pub component_identity: String,
    pub observation_ref: String,
    pub available: bool,
    pub identity_verified: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckpointAdmissionObservation {
    pub admission_ref: String,
    pub descriptor_ref: String,
    pub profile_ref: String,
    pub cohort_ref: String,
    pub generation: u64,
    pub allowed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckpointStepObservation {
    pub step: molten_core::world_snapshot::CheckpointRestoreStep,
    pub observation_ref: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChaosControlDescriptorObservation {
    pub descriptor_ref: String,
    pub cohort_ref: String,
    pub available: bool,
    pub identity_verified: bool,
}

pub trait SnapshotMaterializationPort {
    fn observe_component(
        &mut self,
        component: &molten_core::world_snapshot::CheckpointComponent,
    ) -> molten_node_host::error::Result<CheckpointMaterializationObservation>;
}

pub trait CurrentSnapshotAdmissionPort {
    fn observe_current(
        &mut self,
        descriptor: &molten_core::world_snapshot::CheckpointDescriptor,
        descriptor_ref: &str,
        destination: &molten_core::world_snapshot::CheckpointCohort,
    ) -> molten_node_host::error::Result<CheckpointAdmissionObservation>;
}

pub trait ChaosControlSnapshotDescriptorPort {
    fn observe_descriptor(
        &mut self,
        descriptor: &molten_core::world_snapshot::CheckpointDescriptor,
    ) -> molten_node_host::error::Result<ChaosControlDescriptorObservation>;
}

pub trait SnapshotHostHandlePort {
    fn recreate_handles(&mut self, descriptor_ref: &str) -> molten_node_host::error::Result<String>;
}

pub trait LogicalSnapshotRestorePort {
    fn restore_component(
        &mut self,
        step: molten_core::world_snapshot::CheckpointRestoreStep,
        component: &molten_core::world_snapshot::CheckpointComponent,
        materialization: &CheckpointMaterializationObservation,
    ) -> molten_node_host::error::Result<CheckpointStepObservation>;

    fn activate(&mut self, descriptor_ref: &str) -> molten_node_host::error::Result<String>;
}

pub trait OpaqueSnapshotRestorePort {
    fn restore_exact(
        &mut self,
        descriptor: &molten_core::world_snapshot::CheckpointDescriptor,
        destination: &molten_core::world_snapshot::CheckpointCohort,
    ) -> molten_node_host::error::Result<Vec<CheckpointStepObservation>>;

    fn activate(&mut self, descriptor_ref: &str) -> molten_node_host::error::Result<String>;
}

pub trait SnapshotObservationPort {
    fn publish_observation(&mut self, observation: &CheckpointStepObservation) -> molten_node_host::error::Result<()>;
}

pub trait SnapshotReceiptPort {
    fn publish_receipt(&mut self, receipt_ref: &str, canonical_bytes: &[u8]) -> molten_node_host::error::Result<()>;
}
