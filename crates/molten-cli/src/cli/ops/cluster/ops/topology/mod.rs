//! Bounded Nickel cluster topology validation and single-command `cluster init <topology.ncl>`.
//!
//! Enforces strict size, line, nesting-depth, field-count, and node-count ceilings fail-closed
//! before initializing any state, rejects ambient `import`/unbounded
//! recursion/authority-fabrication keys, and never fabricates production source trust or Raft
//! voter-promotion authority.
// r[impl molten.operator_workflow.dev_cluster_and_embedded_nickel]

mod rules;
#[path = "parser.rs"]
pub(crate) mod syntax;

pub(crate) const CLUSTER_TOPOLOGY_SCHEMA: &str = "aspen.cluster-topology.v1";
pub(crate) const CLUSTER_TOPOLOGY_RECEIPT_SCHEMA: &str = "aspen.cluster-topology-init-receipt.v1";

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct TopologyNodeSpec {
    pub(crate) id: String,
    pub(crate) role: String,
    pub(crate) endpoint: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ValidatedClusterTopology {
    pub(crate) schema: String,
    pub(crate) cluster_id: String,
    pub(crate) config_epoch: u64,
    pub(crate) state_root: Option<std::path::PathBuf>,
    pub(crate) algorithm_profile: String,
    #[serde(rename = "quorum_size")]
    pub(crate) quorum_nodes: usize,
    pub(crate) nodes: Vec<TopologyNodeSpec>,
    pub(crate) topology_digest_blake3: String,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ClusterTopologyInitReceipt {
    pub(crate) schema: String,
    pub(crate) cluster_id: String,
    pub(crate) config_epoch: u64,
    pub(crate) algorithm_profile: String,
    #[serde(rename = "quorum_size")]
    pub(crate) quorum_nodes: usize,
    pub(crate) state_root: String,
    pub(crate) topology_digest_blake3: String,
    pub(crate) initialized_nodes: Vec<String>,
    pub(crate) authority_fabricated: bool,
}

/// Validate a bounded `.ncl` topology manifest fail-closed without executing ambient imports or
/// fabricating production authority.
// r[impl molten.operator_workflow.dev_cluster_and_embedded_nickel]
pub(crate) fn load_bounded_topology(
    path: &std::path::Path,
    max_bytes: u64,
) -> molten::failures::Result<ValidatedClusterTopology> {
    if path.extension().and_then(std::ffi::OsStr::to_str) != Some("ncl") {
        return Err(molten::failures::Failure::invalid_harness(format!(
            "cluster topology {} must have a `.ncl` extension",
            path.display()
        )));
    }
    let effective_limit_bytes = max_bytes.min(self::syntax::MAX_CLUSTER_TOPOLOGY_BYTES);
    if effective_limit_bytes == 0 {
        return Err(molten::failures::Failure::invalid_harness("max_topology_bytes must be > 0"));
    }
    let raw = super::book::read_bounded_regular_text(path, effective_limit_bytes)?;
    let root = self::syntax::parse_bounded_record(&raw)?;
    rules::validate_topology_record(&root, raw.as_bytes())
}

pub(crate) fn write_topology_receipt(
    state_root: &std::path::Path,
    receipt: &ClusterTopologyInitReceipt,
) -> molten::failures::Result<()> {
    let encoded = serde_json::to_vec_pretty(receipt)
        .map_err(|err| molten::failures::Failure::invalid_harness(err.to_string()))?;
    super::book::write_atomic_0600(&state_root.join("cluster-topology-receipt.json"), &encoded)
}
