use super::*;

pub(super) const REFERENCE_WORLD_MAX_CHOICES: u64 = 256;
pub(super) const REFERENCE_WORLD_MAX_EVENTS: u64 = 256;
pub(super) const REFERENCE_WORLD_MAX_VIRTUAL_TICKS: u64 = 4_096;
pub(super) const REFERENCE_WORLD_MAX_TRACE_BYTES: u64 = 1_048_576;
pub(super) const REFERENCE_WORLD_MAX_RESOURCE_UNITS: u64 = 4_096;
pub(super) const REFERENCE_WORLD_MAX_SHRINK_ATTEMPTS: u64 = 256;
pub(super) const REFERENCE_REQUEST_BYTES: u64 = 1;
pub(super) const REFERENCE_FAULT_RESOURCE_COST: u64 = 1;
pub(super) const REFERENCE_FAULT_ACTIVATION_CHOICE: u64 = 1;
pub(super) const REFERENCE_FAULT_DURATION_CHOICES: u64 = 6;
pub(super) const REFERENCE_CHOICE_ID_WIDTH: usize = 4;
pub(super) const RUN_RESOURCE_INCREMENT: u64 = 1;
pub(super) const FIRST_HISTORY_MATERIAL: &str = "fabric-simulation-history-v1";
pub const DEFAULT_REFERENCE_SEED: u64 = 0;
pub const DEFAULT_COMPLETION_DELAY_TICKS: u64 = 8;
pub(super) const SUBMISSION_ACK_MATERIAL: &str = "submitted";
pub(super) const COMPLETION_ACK_MATERIAL: &str = "completed";
pub const REFERENCE_CRASH_ACTIVATION: u64 = 3;
pub(super) const DELIVERY_ACK_MATERIAL: &str = "delivered";
pub(super) const CRASH_ACK_MATERIAL: &str = "crash-recovery";
pub(super) const FIXTURE_FAILING_INVARIANT_ID: &str = "reference-fixture-failing-invariant";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReferenceFixtureRun {
    pub world: SimulatedWorld,
    pub run: Run,
    pub bundle: ReproBundle,
    pub observations: Vec<Observation>,
    pub port_events: Vec<PortEvent>,
    pub differential: Differential,
    pub execution_differential: ExecutionDifferential,
    pub differential_evidence: DifferentialEvidence,
    pub host_evidence_refs: Vec<String>,
    pub crash_recoveries: Vec<ReferenceCrashRecovery>,
    pub service_states: std::collections::BTreeMap<String, ReferenceServiceState>,
    /// The independent protocol oracle evidence of the run.
    pub protocol: ProtocolRunEvidence,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReferenceCrashRecovery {
    pub fault_id: String,
    pub lost_operations: Vec<SimulatedStorageOperation>,
    pub durable_entry_request_refs: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReferenceReplayResult {
    pub comparison: ReplayComparison,
    pub replay: ReferenceFixtureRun,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReferenceShrinkFixture {
    pub original_world: SimulatedWorld,
    pub shrunk_world: SimulatedWorld,
    pub shrink: Shrink,
}

pub(super) struct PreparedReferenceWorld {
    pub(super) world: SimulatedWorld,
    pub(super) hosts: std::collections::BTreeMap<String, crate::system_extension::Dispatcher<ServiceExecutor>>,
    pub(super) admissions: std::collections::BTreeMap<String, crate::system_extension::AdmittedManifest>,
    pub(super) profiles: Vec<SimulatedPortProfile>,
    pub(super) operations: Vec<(crate::fabric::ReferenceSystemKind, String, ReferenceServiceOperation)>,
}

#[derive(Debug)]
pub(super) struct DeterministicPortRouter {
    pub(super) profiles: std::collections::BTreeMap<String, SimulatedPortProfile>,
    pub(super) faults: Vec<SimulationFaultAction>,
    pub(super) current_choice_position: u64,
    pub(super) current_virtual_tick: u64,
    pub(super) dispatching_node: String,
    pub(super) dispatching_request_ref: String,
    pub(super) next_submission_ordinal: u64,
    pub(super) resource_units: u64,
    pub(super) max_resource_units: u64,
    pub(super) events: Vec<PortEvent>,
    pub(super) transport: SimulatedTransportState,
    pub(super) storage: SimulatedStorageState,
    pub(super) opened_partition_faults: std::collections::BTreeSet<String>,
}
