//! Single-process control registry vocabulary and committed entries.
//!
//! Coordination commits through this registry. It serves `local-committed` and `local-stale` reads
//! and denies `linearizable`, because one in-process instance has no replicated read index.

/// Diagnostic for a linearizable read requested from the in-process control registry.
pub const IN_PROCESS_REGISTRY_LINEARIZABLE_UNSUPPORTED: &str =
    "linearizable read unsupported by the in-process control registry: no replicated read index";
pub const CONSENSUS_PROFILE_RAFT: &str = "raft";
pub const CONSENSUS_PROFILE_LEADERLESS_EXPERIMENTAL: &str = "leaderless-quorum-experimental";

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct ControlRegistryKey {
    pub namespace: String,
    pub name: String,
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
