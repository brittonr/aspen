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
// receipts under `value/`. Each module is mounted under a name its items do not repeat; the
// public items are re-exported below.
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
#[path = "consensus/mod.rs"]
mod agreement;
#[path = "engine/mod.rs"]
mod backend;
#[path = "value/manifest.rs"]
mod charter;
#[path = "value/snapshot.rs"]
mod checkpoint;
#[path = "value/fields.rs"]
mod columns;
#[path = "value/parse.rs"]
mod decoding;
#[path = "error.rs"]
mod denial;
#[path = "flow/command.rs"]
mod directive;
#[path = "flow/commit.rs"]
mod finality;
#[path = "runtime.rs"]
mod instance;
#[path = "flow/read.rs"]
mod lookup;
#[path = "value/receipts.rs"]
mod receipts;
#[path = "validate.rs"]
mod screening;
#[path = "state.rs"]
mod standing;
#[path = "flow/propose.rs"]
mod submission;
#[path = "profile.rs"]
mod tuning;
mod types;

#[cfg(test)]
mod tests;

pub use agreement::*;
pub use backend::*;
pub use charter::parse_raft_group_manifest;
pub use charter::raft_group_manifest_value;
pub use charter::raft_group_manifest_value_with_cluster_config;
pub use charter::raft_group_manifest_value_with_profile;
pub use checkpoint::parse_raft_snapshot;
pub use checkpoint::recover_control_registry;
pub use checkpoint::snapshot_control_registry;
pub use denial::RegistryError;
pub use directive::control_registry_command_value;
pub use directive::parse_control_registry_command;
pub use directive::parse_raft_command_envelope;
pub use directive::raft_command_envelope_value;
pub use instance::control_registry_fixture_manifest_value;
pub use instance::control_registry_summary;
pub use instance::new_control_registry_model_runtime;
pub use instance::new_control_registry_production_runtime;
pub use instance::new_control_registry_runtime;
pub use instance::run_control_registry_fixture;
pub use lookup::read_control_registry;
pub use screening::allowed_command_schemas;
pub use standing::control_registry_state_value;
pub use standing::find_entry;
pub use standing::initial_control_registry_state;
pub use standing::parse_control_registry_state;
pub use standing::session_record_value;
pub use submission::CommandScreen;
pub use submission::propose_control_registry_command;
pub use submission::propose_control_registry_transition_core;
pub use tuning::ClusterConsensusConfig;
pub use tuning::ConsensusAlgorithmProfileInput;
pub use tuning::consensus_algorithm_profile_from_cluster_config;
pub use tuning::default_raft_algorithm_profile_input;
pub use tuning::leaderless_experimental_algorithm_profile_input;
pub use tuning::validate_cluster_consensus_config;
pub use types::*;

/// Diagnostic for a linearizable read requested from the in-process control registry.
pub const IN_PROCESS_REGISTRY_LINEARIZABLE_UNSUPPORTED: &str =
    "linearizable read unsupported by the in-process control registry: no replicated read index";
pub const CONSENSUS_PROFILE_RAFT: &str = "raft";
pub const CONSENSUS_PROFILE_LEADERLESS_EXPERIMENTAL: &str = "leaderless-quorum-experimental";
pub const CONSENSUS_PROFILE_VERSION_RAFT: &str = "raft-production-v1";
pub const CONSENSUS_PROFILE_VERSION_LEADERLESS_EXPERIMENTAL: &str = "leaderless-quorum-experimental-v1";
/// The profile version and implementation identity of the live replicated Raft engine
/// (`fabric_consistency::raft`), which consistency groups name as their engine implementation.
pub const CONSENSUS_PROFILE_VERSION_LIVE_RAFT: &str = "live-raft-static-v1";
pub const LIVE_RAFT_IMPLEMENTATION_ID: &str = "live-raft-static-v1";
/// The profile version and implementation identity of the live replicated Raft engine bound to
/// five static voters; its descriptor stays outside the default engine registry.
pub const CONSENSUS_PROFILE_VERSION_LIVE_RAFT_FIVE: &str = "live-raft-static-5-v1";
pub const LIVE_RAFT_FIVE_VOTER_IMPLEMENTATION_ID: &str = "live-raft-static-5-v1";
pub const QUORUM_RULE_MAJORITY_READ_INDEX: &str = "majority-read-index";
pub const QUORUM_RULE_LEADERLESS_MAJORITY: &str = "leaderless-majority";
pub const PRODUCTION_STATUS_ADMITTED: &str = "admitted-production";
pub const PRODUCTION_STATUS_MODEL_ONLY: &str = "model-only-denied-production";
pub const PRODUCTION_STATUS_EXPERIMENTAL: &str = "experimental-denied-production";
/// Denied production unless the environment-scoped policy admits it for that environment alone, on
/// the startup source binding the policy names.
pub const PRODUCTION_STATUS_POLICY_GATED: &str = "policy-gated-denied-production";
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
