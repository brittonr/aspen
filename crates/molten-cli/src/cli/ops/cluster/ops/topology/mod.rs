//! Bounded Nickel cluster topology validation and single-command `cluster init <topology.ncl>`.
//!
//! Enforces strict size, line, nesting-depth, field-count, and node-count ceilings fail-closed
//! before initializing any state, rejects ambient `import`/unbounded
//! recursion/authority-fabrication keys, and never fabricates production source trust or Raft
//! voter-promotion authority.
// r[impl molten.operator_workflow.dev_cluster_and_embedded_nickel]

#[path = "parser.rs"]
pub(crate) mod syntax;

pub(crate) const CLUSTER_TOPOLOGY_SCHEMA: &str = "aspen.cluster-topology.v1";
pub(crate) const CLUSTER_TOPOLOGY_RECEIPT_SCHEMA: &str = "aspen.cluster-topology-init-receipt.v1";
const MAX_TOPOLOGY_NODES: usize = 16;

const FORBIDDEN_AUTHORITY_KEYS: &[&str] = &[
    "production_trust_anchor",
    "source_gate_trust",
    "signed_source_override",
    "allow_unsigned",
    "auto_promote_voter",
    "raft_voter_auto_promote",
];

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
    pub(crate) quorum_size: usize,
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
    pub(crate) quorum_size: usize,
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
    let effective_limit = max_bytes.min(self::syntax::MAX_CLUSTER_TOPOLOGY_BYTES);
    if effective_limit == 0 {
        return Err(molten::failures::Failure::invalid_harness("max_topology_bytes must be > 0"));
    }
    let raw = super::book::read_bounded_regular_text(path, effective_limit)?;
    let root = self::syntax::parse_bounded_record(&raw)?;
    validate_topology_record(&root, raw.as_bytes())
}

pub(crate) fn write_topology_receipt(
    state_root: &std::path::Path,
    receipt: &ClusterTopologyInitReceipt,
) -> molten::failures::Result<()> {
    let encoded = serde_json::to_vec_pretty(receipt)
        .map_err(|err| molten::failures::Failure::invalid_harness(err.to_string()))?;
    super::book::write_atomic_0600(&state_root.join("cluster-topology-receipt.json"), &encoded)
}

fn validate_topology_record(
    root: &std::collections::BTreeMap<String, self::syntax::NclValue>,
    raw_bytes: &[u8],
) -> molten::failures::Result<ValidatedClusterTopology> {
    let allowed_root_keys = [
        "schema",
        "cluster_id",
        "config_epoch",
        "state_root",
        "consensus",
        "nodes",
    ];
    for key in root.keys() {
        if FORBIDDEN_AUTHORITY_KEYS.contains(&key.as_str()) {
            return Err(molten::failures::Failure::invalid_harness(format!(
                "cluster topology key `{key}` is forbidden: cluster init never fabricates authority"
            )));
        }
        if !allowed_root_keys.contains(&key.as_str()) {
            return Err(molten::failures::Failure::invalid_harness(format!(
                "cluster topology contains unknown top-level key `{key}`"
            )));
        }
    }

    let schema = expect_string(root, "schema")?;
    if schema != CLUSTER_TOPOLOGY_SCHEMA {
        return Err(molten::failures::Failure::invalid_harness(format!(
            "unsupported cluster topology schema `{schema}`; expected `{CLUSTER_TOPOLOGY_SCHEMA}`"
        )));
    }
    let cluster_id = expect_string(root, "cluster_id")?;
    validate_slug("cluster_id", &cluster_id)?;

    let config_epoch = match root.get("config_epoch") {
        Some(self::syntax::NclValue::Int(epoch)) if *epoch >= 1 => *epoch,
        Some(_) => {
            return Err(molten::failures::Failure::invalid_harness("cluster topology config_epoch must be >= 1"));
        }
        None => 1,
    };

    let state_root = match root.get("state_root") {
        Some(self::syntax::NclValue::String(path)) if !path.trim().is_empty() => Some(std::path::PathBuf::from(path)),
        Some(_) => {
            return Err(molten::failures::Failure::invalid_harness("cluster topology state_root must be non-empty"));
        }
        None => None,
    };

    let nodes = parse_nodes(root)?;
    let (algorithm_profile, quorum_size) = parse_consensus(root, nodes.len())?;

    let consensus_cfg = molten::quorum::ClusterConsensusConfig {
        algorithm_profile: algorithm_profile.clone(),
        profile_version: Some(molten::quorum::CONSENSUS_PROFILE_VERSION_RAFT.to_owned()),
        placement_ref: None,
        required_evidence_refs: Vec::new(),
    };
    molten::quorum::validate_cluster_consensus_config(&consensus_cfg)?;

    let mut hasher = blake3::Hasher::new();
    hasher.update(CLUSTER_TOPOLOGY_SCHEMA.as_bytes());
    hasher.update(b"\0");
    hasher.update(raw_bytes);
    let topology_digest_blake3 = format!("blake3:{}", hasher.finalize().to_hex());

    Ok(ValidatedClusterTopology {
        schema,
        cluster_id,
        config_epoch,
        state_root,
        algorithm_profile,
        quorum_size,
        nodes,
        topology_digest_blake3,
    })
}

fn parse_consensus(
    root: &std::collections::BTreeMap<String, self::syntax::NclValue>,
    node_count: usize,
) -> molten::failures::Result<(String, usize)> {
    let Some(value) = root.get("consensus") else {
        return Ok((String::from(molten::quorum::CONSENSUS_PROFILE_RAFT), node_count.clamp(1, 3)));
    };
    let self::syntax::NclValue::Record(map) = value else {
        return Err(molten::failures::Failure::invalid_harness("cluster topology consensus must be a Nickel record"));
    };
    for key in map.keys() {
        if FORBIDDEN_AUTHORITY_KEYS.contains(&key.as_str()) {
            return Err(molten::failures::Failure::invalid_harness(format!(
                "cluster topology consensus key `{key}` is forbidden: cluster init never fabricates authority"
            )));
        }
        if !matches!(key.as_str(), "algorithm_profile" | "quorum_size") {
            return Err(molten::failures::Failure::invalid_harness(format!(
                "cluster topology consensus contains unknown key `{key}`"
            )));
        }
    }
    let algorithm_profile = match map.get("algorithm_profile") {
        Some(self::syntax::NclValue::String(profile)) => profile.clone(),
        Some(_) => {
            return Err(molten::failures::Failure::invalid_harness("consensus.algorithm_profile must be a string"));
        }
        None => String::from(molten::quorum::CONSENSUS_PROFILE_RAFT),
    };
    let quorum_size = match map.get("quorum_size") {
        Some(self::syntax::NclValue::Int(size)) => usize::try_from(*size).map_err(|_| {
            molten::failures::Failure::invalid_harness(format!(
                "consensus.quorum_size ({size}) must be within 1..={node_count}"
            ))
        })?,
        Some(_) => {
            return Err(molten::failures::Failure::invalid_harness("consensus.quorum_size must be a positive integer"));
        }
        None => node_count,
    };
    if quorum_size == 0 || quorum_size > node_count {
        return Err(molten::failures::Failure::invalid_harness(format!(
            "consensus.quorum_size ({quorum_size}) must be within 1..={node_count}"
        )));
    }
    Ok((algorithm_profile, quorum_size))
}

fn parse_nodes(
    root: &std::collections::BTreeMap<String, self::syntax::NclValue>,
) -> molten::failures::Result<Vec<TopologyNodeSpec>> {
    let Some(self::syntax::NclValue::List(items)) = root.get("nodes") else {
        return Err(molten::failures::Failure::invalid_harness("cluster topology requires a `nodes` list"));
    };
    if items.is_empty() || items.len() > MAX_TOPOLOGY_NODES {
        return Err(molten::failures::Failure::invalid_harness(format!(
            "cluster topology nodes count {} must be within 1..={MAX_TOPOLOGY_NODES}",
            items.len()
        )));
    }
    let mut seen = std::collections::BTreeSet::new();
    let mut out = Vec::with_capacity(items.len());
    for item in items {
        let spec = parse_single_node(item)?;
        validate_slug("node.id", &spec.id)?;
        if !seen.insert(spec.id.clone()) {
            return Err(molten::failures::Failure::invalid_harness(format!(
                "duplicate topology node id `{}`",
                spec.id
            )));
        }
        out.push(spec);
    }
    Ok(out)
}

fn parse_single_node(item: &self::syntax::NclValue) -> molten::failures::Result<TopologyNodeSpec> {
    match item {
        self::syntax::NclValue::String(id) => Ok(TopologyNodeSpec {
            id: id.clone(),
            role: String::from("learner"),
            endpoint: None,
        }),
        self::syntax::NclValue::Record(rec) => {
            for key in rec.keys() {
                if FORBIDDEN_AUTHORITY_KEYS.contains(&key.as_str()) {
                    return Err(molten::failures::Failure::invalid_harness(format!(
                        "topology node key `{key}` is forbidden"
                    )));
                }
                if !matches!(key.as_str(), "id" | "role" | "endpoint") {
                    return Err(molten::failures::Failure::invalid_harness(format!(
                        "topology node contains unknown key `{key}`"
                    )));
                }
            }
            let id = expect_string(rec, "id")?;
            let role = match rec.get("role") {
                Some(self::syntax::NclValue::String(r)) => r.clone(),
                Some(_) => {
                    return Err(molten::failures::Failure::invalid_harness("topology node role must be a string"));
                }
                None => String::from("learner"),
            };
            if !matches!(role.as_str(), "seed" | "learner" | "witness" | "worker") {
                return Err(molten::failures::Failure::invalid_harness(format!(
                    "unsupported topology node role `{role}` (allowed: seed, learner, witness, worker)"
                )));
            }
            let endpoint = match rec.get("endpoint") {
                Some(self::syntax::NclValue::String(ep)) if !ep.trim().is_empty() => Some(ep.clone()),
                Some(_) => {
                    return Err(molten::failures::Failure::invalid_harness("topology node endpoint must be non-empty"));
                }
                None => None,
            };
            Ok(TopologyNodeSpec { id, role, endpoint })
        }
        _ => Err(molten::failures::Failure::invalid_harness("topology node must be a string or record")),
    }
}

fn expect_string(
    map: &std::collections::BTreeMap<String, self::syntax::NclValue>,
    key: &str,
) -> molten::failures::Result<String> {
    match map.get(key) {
        Some(self::syntax::NclValue::String(value)) => Ok(value.clone()),
        Some(_) => Err(molten::failures::Failure::invalid_harness(format!("topology field `{key}` must be a string"))),
        None => Err(molten::failures::Failure::invalid_harness(format!("topology missing required field `{key}`"))),
    }
}

fn validate_slug(field: &str, value: &str) -> molten::failures::Result<()> {
    if value.is_empty()
        || value.len() > 128
        || value.starts_with('.')
        || value.contains("..")
        || !value.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
    {
        return Err(molten::failures::Failure::invalid_harness(format!("invalid topology {field} `{value}`")));
    }
    Ok(())
}
