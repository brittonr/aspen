//! Root facade of the single-process control registry (`quorum` / `raft_control_plane`).
//!
//! The registry itself is the `no_std` kernel `molten_coordination_core::roster`; this module
//! re-exports its types and keeps the shell around it: functions under their old names returning
//! `molten_node_host::error::Result`, the text [`TextCommandScreen`] proposals classify unknown
//! commands with, the serde form of [`ClusterConsensusConfig`], and Redb persistence.

mod durable;

#[cfg(test)]
mod golden;
#[cfg(test)]
mod tests;

pub use durable::ControlRegistryStoreStatus;
pub use durable::control_registry_store_status;
pub use durable::persist_control_registry_runtime;
pub use molten_coordination_core::roster::*;
pub use molten_coordination_core::vocab::READ_CONSISTENCY_LINEARIZABLE;
pub use molten_coordination_core::vocab::READ_CONSISTENCY_LOCAL_COMMITTED;
pub use molten_coordination_core::vocab::READ_CONSISTENCY_LOCAL_STALE;

type PackedValue = molten_preserves_core::model::PackedValue;
type Failure = molten_node_host::error::Failure;
type Result<T, E = Failure> = core::result::Result<T, E>;

/// Payload markers of actor, protocol, gossip, docs, blob, script and choreography traffic, which
/// never belongs in the control registry.
const NON_CONTROL_PLANE_MARKERS: [&str; 10] = [
    "actor-message",
    "protocol-message",
    "remote-dataspace-envelope",
    "gossip",
    "docs",
    "blob-transfer",
    "chunk-manifest",
    "global-script",
    "comm",
    "choreography-step",
];

/// Classifies a command that is not a control-registry command by its Preserves text rendering.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TextCommandScreen;

impl CommandScreen for TextCommandScreen {
    fn carries_non_control_plane_payload(&self, command: &PackedValue) -> bool {
        let text = molten_preserves_shell::iovalue_from_packed(command)
            .and_then(|value| molten_preserves_shell::to_text(&value))
            .unwrap_or_else(|_| "<unrenderable>".to_owned());
        NON_CONTROL_PLANE_MARKERS.iter().any(|marker| text.contains(marker))
    }
}

/// The cluster's consensus selection as runtime configuration deserializes it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ClusterConsensusConfig {
    #[serde(default = "default_consensus_algorithm_profile_name")]
    pub algorithm_profile: String,
    #[serde(default = "absent_consensus_profile_version")]
    pub profile_version: Option<String>,
    #[serde(default = "absent_consensus_placement_ref")]
    pub placement_ref: Option<String>,
    #[serde(default = "no_required_consensus_evidence_refs")]
    pub required_evidence_refs: Vec<String>,
}

impl Default for ClusterConsensusConfig {
    fn default() -> Self {
        Self {
            algorithm_profile: CONSENSUS_PROFILE_RAFT.to_owned(),
            profile_version: Some(CONSENSUS_PROFILE_VERSION_RAFT.to_owned()),
            placement_ref: None,
            required_evidence_refs: Vec::new(),
        }
    }
}

impl ClusterConsensusConfig {
    /// The kernel form of this configuration.
    pub fn to_kernel(&self) -> molten_coordination_core::roster::ClusterConsensusConfig {
        molten_coordination_core::roster::ClusterConsensusConfig {
            algorithm_profile: self.algorithm_profile.clone(),
            profile_version: self.profile_version.clone(),
            placement_ref: self.placement_ref.clone(),
            required_evidence_refs: self.required_evidence_refs.clone(),
        }
    }
}

fn default_consensus_algorithm_profile_name() -> String {
    CONSENSUS_PROFILE_RAFT.to_owned()
}

const fn absent_consensus_profile_version() -> Option<String> {
    None
}

const fn absent_consensus_placement_ref() -> Option<String> {
    None
}

const fn no_required_consensus_evidence_refs() -> Vec<String> {
    Vec::new()
}

// r[impl molten.consensus.cluster_config_selection]
pub fn validate_cluster_consensus_config(config: &ClusterConsensusConfig) -> Result<()> {
    molten_coordination_core::roster::validate_cluster_consensus_config(&config.to_kernel())
        .map_err(Failure::from_kernel)
}

pub fn consensus_algorithm_profile_from_cluster_config(
    input: &RaftGroupManifestInput,
    config: &ClusterConsensusConfig,
) -> Result<ConsensusAlgorithmProfileInput> {
    molten_coordination_core::roster::consensus_algorithm_profile_from_cluster_config(input, &config.to_kernel())
        .map_err(Failure::from_kernel)
}

pub fn raft_group_manifest_value_with_cluster_config(
    input: &RaftGroupManifestInput,
    config: &ClusterConsensusConfig,
) -> Result<PackedValue> {
    molten_coordination_core::roster::raft_group_manifest_value_with_cluster_config(input, &config.to_kernel())
        .map_err(Failure::from_kernel)
}

pub fn default_raft_algorithm_profile_input(input: &RaftGroupManifestInput) -> Result<ConsensusAlgorithmProfileInput> {
    Ok(molten_coordination_core::roster::default_raft_algorithm_profile_input(input))
}

/// Proposes `envelope_value`, classifying a command that does not parse with [`TextCommandScreen`].
pub fn propose_control_registry_command(
    runtime: &mut ControlRegistryRuntime,
    envelope_value: &PackedValue,
) -> Result<ControlRegistryProposal> {
    molten_coordination_core::roster::propose_control_registry_command(runtime, envelope_value, &TextCommandScreen)
        .map_err(Failure::from_kernel)
}

// r[impl molten.consensus_engine_traits.pure_transition_core]
pub fn propose_control_registry_transition_core(
    runtime: &ControlRegistryRuntime,
    envelope_value: &PackedValue,
) -> Result<ControlRegistryTransition> {
    molten_coordination_core::roster::propose_control_registry_transition_core(
        runtime,
        envelope_value,
        &TextCommandScreen,
    )
    .map_err(Failure::from_kernel)
}

pub fn run_control_registry_fixture() -> Result<ControlRegistryRuntime> {
    molten_coordination_core::roster::run_control_registry_fixture(&TextCommandScreen).map_err(Failure::from_kernel)
}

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
