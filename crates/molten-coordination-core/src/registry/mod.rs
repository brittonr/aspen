//! Single-process control registry: group manifests and consensus profiles, commands and their
//! envelopes, the committed registry state, log entries with commit, registry, predicate and read
//! receipts, snapshots and recovery, and the placement, simulation and engine-registry evidence
//! around them.
//!
//! Coordination commits through this registry. It serves `local-committed` and `local-stale` reads
//! and denies `linearizable`, because one in-process instance has no replicated read index.
//!
//! Every value is a canonical `PackedValue` whose bytes, and so whose `blake3:` refs, equal the
//! encoding the `molten` shell produced before this kernel existed. The shell keeps Redb
//! persistence and the text rendering behind [`CommandScreen`].
// r[impl molten.coordination.no_std_coordination_and_registry_kernel]

// Command, proposal, commit and read transitions live under `flow/`; value encoders, decoders and
// receipts under `value/`.
#[path = "flow/command.rs"]
mod command;
#[path = "flow/commit.rs"]
mod commit;
mod consensus;
mod engine;
mod error;
#[path = "value/fields.rs"]
mod fields;
#[path = "value/manifest.rs"]
mod manifest;
#[path = "value/parse.rs"]
mod parse;
mod profile;
#[path = "flow/propose.rs"]
mod propose;
#[path = "flow/read.rs"]
mod read;
#[path = "value/receipts.rs"]
mod receipts;
mod runtime;
#[path = "value/snapshot.rs"]
mod snapshot;
mod state;
mod types;
mod validate;

#[cfg(test)]
mod tests;

pub use command::control_registry_command_value;
pub use command::parse_control_registry_command;
pub use command::parse_raft_command_envelope;
pub use command::raft_command_envelope_value;
pub use consensus::*;
pub use engine::*;
pub use error::RegistryError;
pub use manifest::parse_raft_group_manifest;
pub use manifest::raft_group_manifest_value;
pub use manifest::raft_group_manifest_value_with_cluster_config;
pub use manifest::raft_group_manifest_value_with_profile;
pub use profile::ClusterConsensusConfig;
pub use profile::ConsensusAlgorithmProfileInput;
pub use profile::consensus_algorithm_profile_from_cluster_config;
pub use profile::default_raft_algorithm_profile_input;
pub use profile::leaderless_experimental_algorithm_profile_input;
pub use profile::validate_cluster_consensus_config;
pub use propose::CommandScreen;
pub use propose::propose_control_registry_command;
pub use propose::propose_control_registry_transition_core;
pub use read::read_control_registry;
pub use runtime::control_registry_fixture_manifest_value;
pub use runtime::control_registry_summary;
pub use runtime::new_control_registry_model_runtime;
pub use runtime::new_control_registry_production_runtime;
pub use runtime::new_control_registry_runtime;
pub use runtime::run_control_registry_fixture;
pub use snapshot::parse_raft_snapshot;
pub use snapshot::recover_control_registry;
pub use snapshot::snapshot_control_registry;
pub use state::control_registry_state_value;
pub use state::find_entry;
pub use state::initial_control_registry_state;
pub use state::parse_control_registry_state;
pub use state::session_record_value;
pub use types::*;
pub use validate::allowed_command_schemas;

/// Diagnostic for a linearizable read requested from the in-process control registry.
pub const IN_PROCESS_REGISTRY_LINEARIZABLE_UNSUPPORTED: &str =
    "linearizable read unsupported by the in-process control registry: no replicated read index";
pub const CONSENSUS_PROFILE_RAFT: &str = "raft";
pub const CONSENSUS_PROFILE_LEADERLESS_EXPERIMENTAL: &str = "leaderless-quorum-experimental";
pub const CONSENSUS_PROFILE_VERSION_RAFT: &str = "raft-production-v1";
pub const CONSENSUS_PROFILE_VERSION_LEADERLESS_EXPERIMENTAL: &str = "leaderless-quorum-experimental-v1";
pub const QUORUM_RULE_MAJORITY_READ_INDEX: &str = "majority-read-index";
pub const QUORUM_RULE_LEADERLESS_MAJORITY: &str = "leaderless-majority";
pub const PRODUCTION_STATUS_ADMITTED: &str = "admitted-production";
pub const PRODUCTION_STATUS_MODEL_ONLY: &str = "model-only-denied-production";
pub const PRODUCTION_STATUS_EXPERIMENTAL: &str = "experimental-denied-production";
/// The state machine a control-registry group manifest must name.
pub const CONTROL_REGISTRY_STATE_MACHINE: &str = "control-registry-v1";
pub const READ_MODE_READ_INDEX: &str = "read-index";
/// The group id of the built-in fixture group.
pub const DEFAULT_GROUP_ID: &str = "raft:control";
/// Marker check naming the evaluator of every registry predicate receipt.
const IN_PROCESS_REGISTRY_CHECK: &str = "in-process-registry";

pub const MAX_RAFT_MEMBERS: usize = 32;
const MAX_RAFT_REFS: usize = 4096;
const MAX_RAFT_COMMANDS: usize = 128;
const MAX_RAFT_ENTRIES: usize = 4096;
const MAX_RAFT_DIAGNOSTICS: usize = 256;
const RAFT_GROUP_MANIFEST_FIELD_COUNT: u64 = 18;

const _: () = assert!(MAX_RAFT_MEMBERS <= 1024);
const _: () = assert!(MAX_RAFT_REFS <= 100_000);
const _: () = assert!(MAX_RAFT_COMMANDS <= 10_000);
const _: () = assert!(MAX_RAFT_ENTRIES <= 100_000);
const _: () = assert!(MAX_RAFT_DIAGNOSTICS <= 10_000);

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct ControlRegistryKey {
    pub namespace: String,
    pub name: String,
}

impl ControlRegistryKey {
    /// The key an entry is stored under.
    pub fn of(entry: &ControlRegistryEntry) -> Self {
        Self {
            namespace: entry.namespace.clone(),
            name: entry.name.clone(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ControlRegistryEntry {
    pub namespace: String,
    pub name: String,
    pub target_ref: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClientSessionRecord {
    pub client_session: String,
    pub sequence: u64,
    pub result_command_ref: String,
}

/// A deterministic fixture ref: the identity of `<raft-control-fixture-ref label>`.
fn synthetic_ref(label: &str) -> String {
    let fields = vec![molten_preserves_core::build::string(label)];
    molten_preserves_core::build::canonical_hash(&molten_preserves_core::build::record(
        "raft-control-fixture-ref",
        fields,
    ))
}
