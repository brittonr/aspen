#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SnapshotMaterializationObservation {
    pub component_identity: String,
    pub observation_ref: String,
    pub available: bool,
    pub identity_verified: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SnapshotAdmissionObservation {
    pub admission_ref: String,
    pub descriptor_ref: String,
    pub profile_ref: String,
    pub cohort_ref: String,
    pub generation: u64,
    pub allowed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SnapshotStepObservation {
    pub step: molten_core::world_snapshot::SnapshotRestoreStep,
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
        component: &molten_core::world_snapshot::SnapshotComponent,
    ) -> molten_node_host::error::Result<SnapshotMaterializationObservation>;
}

pub trait CurrentSnapshotAdmissionPort {
    fn observe_current(
        &mut self,
        descriptor: &molten_core::world_snapshot::SnapshotDescriptor,
        descriptor_ref: &str,
        destination: &molten_core::world_snapshot::SnapshotCohort,
    ) -> molten_node_host::error::Result<SnapshotAdmissionObservation>;
}

pub trait ChaosControlSnapshotDescriptorPort {
    fn observe_descriptor(
        &mut self,
        descriptor: &molten_core::world_snapshot::SnapshotDescriptor,
    ) -> molten_node_host::error::Result<ChaosControlDescriptorObservation>;
}

pub trait SnapshotHostHandlePort {
    fn recreate_handles(&mut self, descriptor_ref: &str) -> molten_node_host::error::Result<String>;
}

pub trait LogicalSnapshotRestorePort {
    fn restore_component(
        &mut self,
        step: molten_core::world_snapshot::SnapshotRestoreStep,
        component: &molten_core::world_snapshot::SnapshotComponent,
        materialization: &SnapshotMaterializationObservation,
    ) -> molten_node_host::error::Result<SnapshotStepObservation>;

    fn activate(&mut self, descriptor_ref: &str) -> molten_node_host::error::Result<String>;
}

pub trait OpaqueSnapshotRestorePort {
    fn restore_exact(
        &mut self,
        descriptor: &molten_core::world_snapshot::SnapshotDescriptor,
        destination: &molten_core::world_snapshot::SnapshotCohort,
    ) -> molten_node_host::error::Result<Vec<SnapshotStepObservation>>;

    fn activate(&mut self, descriptor_ref: &str) -> molten_node_host::error::Result<String>;
}

pub trait SnapshotObservationPort {
    fn publish_observation(&mut self, observation: &SnapshotStepObservation) -> molten_node_host::error::Result<()>;
}

pub trait SnapshotReceiptPort {
    fn publish_receipt(&mut self, receipt_ref: &str, canonical_bytes: &[u8]) -> molten_node_host::error::Result<()>;
}
