use molten_coordination_core::roster::shapes::*;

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
pub fn propose_control_registry_transition_kernel(
    runtime: &ControlRegistryRuntime,
    envelope_value: &PackedValue,
) -> Result<ControlRegistryTransition> {
    molten_coordination_core::roster::propose_control_registry_transition_kernel(
        runtime,
        envelope_value,
        &TextCommandScreen,
    )
    .map_err(Failure::from_kernel)
}

pub fn run_control_registry_fixture() -> Result<ControlRegistryRuntime> {
    molten_coordination_core::roster::run_control_registry_fixture(&TextCommandScreen).map_err(Failure::from_kernel)
}
