//! Whole-cluster recorded-trace pre-canary replay gate (Wave 9).
//!
//! Pure functional core evaluating recorded 5-node cluster traces (`molten-fabric-time` +
//! `molten-distributed-multinode-core`) replayed against a shadow `molten-executable-extent` +
//! `molten-spacewasm` world and verifying `molten-reliability-model-core` SLO invariants prior to
//! Kiln `canary_rollout`.

mod digest;
mod evaluate;
mod model;

#[cfg(test)]
mod tests;

pub use evaluate::evaluate_cluster_pre_canary_replay;
pub use evaluate::verify_cluster_pre_canary_report;
pub use model::ClusterPreCanaryError;
pub use model::ClusterPreCanaryReplayReport;
pub use model::ClusterSloThresholds;
pub use model::RecordedNodeTrace;
pub use model::ShadowNodeReplayObservation;
pub use model::ShadowRuntimeSpec;

/// Canonical schema version for whole-cluster pre-canary replay reports.
pub const CLUSTER_PRE_CANARY_SCHEMA_V1: &str = "aspen.cluster-pre-canary-replay.v1";

/// Domain-separation tag for canonical pre-canary replay report digests.
pub const CLUSTER_PRE_CANARY_DOMAIN_V1: &str = "aspen.cluster-pre-canary-replay.v1";

/// Minimum number of cluster nodes required for whole-cluster pre-canary trace replay.
pub const MIN_CANARY_CLUSTER_NODES: usize = 5;

/// Maximum number of cluster nodes admitted in one pre-canary replay gate evaluation.
pub const MAX_CLUSTER_NODES: usize = 64;

/// Maximum byte length of a node identifier.
pub const MAX_NODE_ID_BYTES: usize = 128;
