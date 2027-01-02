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
mod agreement;
mod backend;
#[path = "value/charter.rs"]
mod charter;
#[path = "flow/checkpoint.rs"]
mod checkpoint;
#[path = "value/columns.rs"]
mod columns;
#[path = "value/decoding.rs"]
mod decoding;
mod denial;
#[path = "value/directive.rs"]
mod directive;
#[path = "flow/finality.rs"]
mod finality;
#[path = "flow/instance.rs"]
mod instance;
#[path = "flow/lookup.rs"]
mod lookup;
#[path = "value/receipts.rs"]
mod receipts;
mod screening;
mod standing;
#[path = "flow/submission.rs"]
mod submission;
mod tuning;
mod types;

#[cfg(test)]
mod tests;

mod flow_exports {
    pub use super::checkpoint::*;
    pub use super::instance::*;
    pub use super::lookup::*;
    pub use super::screening::*;
    pub use super::standing::*;
    pub use super::submission::*;
}

mod value_exports {
    pub use super::charter::*;
    pub use super::denial::*;
    pub use super::directive::*;
    pub use super::tuning::*;
}

mod profile_tags {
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
}

mod status_tags {
    pub const PRODUCTION_STATUS_ADMITTED: &str = "admitted-production";
    pub const PRODUCTION_STATUS_MODEL_ONLY: &str = "model-only-denied-production";
    pub const PRODUCTION_STATUS_EXPERIMENTAL: &str = "experimental-denied-production";
    /// Denied production unless the environment-scoped policy admits it for that environment alone,
    /// on the startup source binding the policy names.
    pub const PRODUCTION_STATUS_POLICY_GATED: &str = "policy-gated-denied-production";
    /// The state machine a control-registry group manifest must name.
    pub const CONTROL_REGISTRY_STATE_MACHINE: &str = "control-registry-v1";
    pub const READ_MODE_READ_INDEX: &str = "read-index";
    /// The group id of the built-in fixture group.
    pub const DEFAULT_GROUP_ID: &str = "raft:control";
    pub const MAX_RAFT_MEMBERS: usize = 32;
}

/// Non-shadowed types, constants, and passthrough helpers for shells that wrap the fallible
/// registry functions with shell `Failure` results.
pub mod shapes {
    pub use super::ClientSessionRecord;
    pub use super::ControlRegistryEntry;
    pub use super::ControlRegistryKey;
    pub use super::agreement::ConsensusClaimBoundaryInput;
    pub use super::agreement::ConsensusClaimBoundaryReceipt;
    pub use super::agreement::ConsensusPlacementInput;
    pub use super::agreement::ConsensusPlacementReport;
    pub use super::agreement::ConsensusSimulationInput;
    pub use super::agreement::ConsensusSimulationReceipt;
    pub use super::backend::passthrough::*;
    pub use super::backend::shapes::*;
    pub use super::passthrough_extras::*;
}

mod passthrough_extras {
    pub use super::agreement::SCENARIO_CONCURRENT_PROPOSAL_RESOLUTION;
    pub use super::agreement::SCENARIO_LEADERLESS_MISSING_EVIDENCE;
    pub use super::agreement::SCENARIO_LEADERLESS_NON_LEADER_PROGRESS;
    pub use super::agreement::SCENARIO_MAJORITY_PROGRESS;
    pub use super::agreement::SCENARIO_MINORITY_DENIAL;
    pub use super::agreement::SCENARIO_STALE_READ_CLASSIFICATION;
    pub use super::agreement::SCENARIO_UNSAFE_PLACEMENT;
    pub use super::denial::RegistryError;
    pub use super::profile_tags::*;
    pub use super::status_tags::*;
    pub use super::types::*;
    pub use super::unwrapped_helpers::*;
}

mod unwrapped_helpers {
    pub use super::instance::control_registry_summary;
    pub use super::screening::allowed_command_schemas;
    pub use super::standing::RegistryEntryKey;
    pub use super::standing::find_entry;
    pub use super::standing::session_record_value;
    pub use super::submission::CommandScreen;
    pub use super::tuning::ConsensusAlgorithmProfileInput;
    pub use super::tuning::leaderless_experimental_algorithm_profile_input;
}

pub use self::agreement::*;
pub use self::backend::*;
pub use self::flow_exports::*;
pub use self::profile_tags::*;
pub use self::status_tags::*;
pub use self::types::*;
pub use self::value_exports::*;

/// Marker check naming the evaluator of every registry predicate receipt.
const IN_PROCESS_REGISTRY_CHECK: &str = "in-process-registry";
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
