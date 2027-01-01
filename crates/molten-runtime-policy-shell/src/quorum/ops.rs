/// Kernel functions under their old names, returning `molten_node_host::error::Result` with the
/// kernel's failure class and message.
macro_rules! shell_results {
    ($(fn $name:ident($($arg:ident: $ty:ty),* $(,)?) -> $ret:ty;)+) => {
        $(
            pub fn $name($($arg: $ty),*) -> Result<$ret> {
                molten_coordination_core::roster::$name($($arg),*).map_err(Failure::from_kernel)
            }
        )+
    };
}

mod records {
    use molten_coordination_core::roster::shapes::*;

    type PackedValue = molten_preserves_core::model::PackedValue;
    type Failure = molten_node_host::error::Failure;
    type Result<T, E = Failure> = core::result::Result<T, E>;

    shell_results! {
        fn raft_group_manifest_value(input: &RaftGroupManifestInput) -> PackedValue;
        fn raft_group_manifest_value_with_profile(
            input: &RaftGroupManifestInput,
            profile: &ConsensusAlgorithmProfileInput,
        ) -> PackedValue;
        fn parse_raft_group_manifest(value: &PackedValue) -> RaftGroupManifest;
        fn control_registry_command_value(input: &ControlRegistryCommandInput) -> PackedValue;
        fn parse_control_registry_command(value: &PackedValue) -> ControlRegistryCommand;
        fn raft_command_envelope_value(input: &RaftCommandEnvelopeInput) -> PackedValue;
        fn parse_raft_command_envelope(value: &PackedValue) -> RaftCommandEnvelope;
        fn initial_control_registry_state() -> ControlRegistryState;
        fn control_registry_state_value(
            entries: Vec<ControlRegistryEntry>,
            client_sessions: Vec<ClientSessionRecord>,
        ) -> PackedValue;
        fn parse_control_registry_state(value: &PackedValue) -> ControlRegistryState;
    }
}

mod lifecycle {
    use molten_coordination_core::roster::shapes::*;

    type PackedValue = molten_preserves_core::model::PackedValue;
    type Failure = molten_node_host::error::Failure;
    type Result<T, E = Failure> = core::result::Result<T, E>;

    shell_results! {
        fn new_control_registry_runtime(manifest_value: &PackedValue) -> ControlRegistryRuntime;
        fn new_control_registry_model_runtime(manifest_value: &PackedValue) -> ControlRegistryRuntime;
        fn new_control_registry_production_runtime(manifest_value: &PackedValue) -> ControlRegistryRuntime;
        fn read_control_registry(input: &ControlRegistryReadInput<'_>) -> RaftReadReceipt;
        fn snapshot_control_registry(input: &RaftSnapshotInput) -> RaftSnapshot;
        fn parse_raft_snapshot(value: &PackedValue) -> RaftSnapshot;
        fn recover_control_registry(input: &RaftRecoveryInput) -> RaftRecoveryReceipt;
        fn control_registry_fixture_manifest_value() -> PackedValue;
        fn consensus_placement_report(input: &ConsensusPlacementInput) -> ConsensusPlacementReport;
        fn parse_consensus_placement_report(value: &PackedValue) -> ConsensusPlacementReport;
        fn consensus_claim_boundary_receipt(input: &ConsensusClaimBoundaryInput) -> ConsensusClaimBoundaryReceipt;
    }
}

mod simulation {
    use molten_coordination_core::roster::shapes::*;

    type PackedValue = molten_preserves_core::model::PackedValue;
    type Failure = molten_node_host::error::Failure;
    type Result<T, E = Failure> = core::result::Result<T, E>;

    shell_results! {
        fn parse_consensus_claim_boundary_receipt(value: &PackedValue) -> ConsensusClaimBoundaryReceipt;
        fn run_consensus_simulation(input: &ConsensusSimulationInput) -> ConsensusSimulationReceipt;
        fn parse_consensus_simulation_receipt(value: &PackedValue) -> ConsensusSimulationReceipt;
        fn unsupported_consensus_capability(engine_profile: &str, capability: &str) -> ();
        fn default_consensus_engine_registry() -> ConsensusEngineRegistry;
        fn default_raft_engine_descriptor() -> ConsensusEngineDescriptor;
        fn parse_consensus_engine_descriptor(value: &PackedValue) -> ConsensusEngineDescriptor;
        fn parse_consensus_engine_registry(value: &PackedValue) -> ConsensusEngineRegistry;
        fn admit_consensus_engine(
            registry: &ConsensusEngineRegistry,
            input: &ConsensusEngineAdmissionInput,
        ) -> ConsensusEngineAdmissionReceipt;
        fn parse_consensus_engine_admission_receipt(value: &PackedValue) -> ConsensusEngineAdmissionReceipt;
        fn resolve_control_registry_engine(manifest: &RaftGroupManifest) -> ConsensusEngineAdmissionReceipt;
    }
}

mod governance {
    use molten_coordination_core::roster::shapes::*;

    type PackedValue = molten_preserves_core::model::PackedValue;
    type Failure = molten_node_host::error::Failure;
    type Result<T, E = Failure> = core::result::Result<T, E>;

    shell_results! {
        fn resolve_control_registry_model_engine(manifest: &RaftGroupManifest) -> ConsensusEngineAdmissionReceipt;
        fn normalized_raft_commit_receipt_value(receipt: &RaftCommitReceipt, engine_epoch: u64) -> PackedValue;
        fn normalized_raft_read_receipt_value(receipt: &RaftReadReceipt, engine_epoch: u64) -> PackedValue;
        fn parse_consensus_engine_receipt(value: &PackedValue) -> ConsensusEngineReceipt;
        fn consensus_engine_switchover_receipt(
            input: &ConsensusEngineSwitchoverInput,
        ) -> ConsensusEngineSwitchoverReceipt;
        fn consensus_engine_model_switchover_receipt(
            input: &ConsensusEngineSwitchoverInput,
        ) -> ConsensusEngineSwitchoverReceipt;
        fn parse_consensus_engine_switchover_receipt(value: &PackedValue) -> ConsensusEngineSwitchoverReceipt;
        fn consensus_engine_epoch_gate(input: &ConsensusEngineEpochGateInput) -> ConsensusEngineEpochGateReceipt;
        fn parse_consensus_engine_epoch_gate(value: &PackedValue) -> ConsensusEngineEpochGateReceipt;
        fn consensus_engine_conformance_receipt(
            input: &ConsensusEngineConformanceInput,
        ) -> ConsensusEngineConformanceReceipt;
        fn parse_consensus_engine_conformance_receipt(value: &PackedValue) -> ConsensusEngineConformanceReceipt;
    }
}

pub use self::governance::*;
pub use self::lifecycle::*;
pub use self::records::*;
pub use self::simulation::*;
