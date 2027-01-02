const MAX_TOPOLOGY_NODES: usize = 16;

const FORBIDDEN_AUTHORITY_KEYS: &[&str] = &[
    "production_trust_anchor",
    "source_gate_trust",
    "signed_source_override",
    "allow_unsigned",
    "auto_promote_voter",
    "raft_voter_auto_promote",
];

fn validate_root_keys(
    root: &std::collections::BTreeMap<String, super::syntax::NclValue>,
) -> molten::failures::Result<()> {
    const ALLOWED: &[&str] = &[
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
        if !ALLOWED.contains(&key.as_str()) {
            return Err(molten::failures::Failure::invalid_harness(format!(
                "cluster topology contains unknown top-level key `{key}`"
            )));
        }
    }
    debug_assert!(root.keys().all(|key| ALLOWED.contains(&key.as_str())));
    debug_assert!(root.keys().all(|key| !FORBIDDEN_AUTHORITY_KEYS.contains(&key.as_str())));
    Ok(())
}

pub(super) fn validate_topology_record(
    root: &std::collections::BTreeMap<String, super::syntax::NclValue>,
    raw_bytes: &[u8],
) -> molten::failures::Result<super::ValidatedClusterTopology> {
    validate_root_keys(root)?;

    let schema = expect_string(root, "schema")?;
    if schema != super::CLUSTER_TOPOLOGY_SCHEMA {
        return Err(molten::failures::Failure::invalid_harness(format!(
            "unsupported cluster topology schema `{schema}`; expected `{}`",
            super::CLUSTER_TOPOLOGY_SCHEMA
        )));
    }
    let cluster_id = expect_string(root, "cluster_id")?;
    validate_slug(FieldLabel("cluster_id"), &cluster_id)?;

    let config_epoch = match root.get("config_epoch") {
        Some(super::syntax::NclValue::Int(epoch)) if *epoch >= 1 => *epoch,
        Some(_) => {
            return Err(molten::failures::Failure::invalid_harness("cluster topology config_epoch must be >= 1"));
        }
        None => 1,
    };

    let state_root = match root.get("state_root") {
        Some(super::syntax::NclValue::String(path)) if !path.trim().is_empty() => Some(std::path::PathBuf::from(path)),
        Some(_) => {
            return Err(molten::failures::Failure::invalid_harness("cluster topology state_root must be non-empty"));
        }
        None => None,
    };

    let nodes = parse_nodes(root)?;
    let (algorithm_profile, quorum_nodes) = parse_consensus(root, nodes.len())?;

    let consensus_cfg = molten::quorum::ClusterConsensusConfig {
        algorithm_profile: algorithm_profile.clone(),
        profile_version: Some(molten::quorum::CONSENSUS_PROFILE_VERSION_RAFT.to_owned()),
        placement_ref: None,
        required_evidence_refs: Vec::new(),
    };
    molten::quorum::validate_cluster_consensus_config(&consensus_cfg)?;

    let mut hasher = blake3::Hasher::new();
    hasher.update(super::CLUSTER_TOPOLOGY_SCHEMA.as_bytes());
    hasher.update(b"\0");
    hasher.update(raw_bytes);
    let topology_digest_blake3 = format!("blake3:{}", hasher.finalize().to_hex());
    debug_assert!(topology_digest_blake3.starts_with("blake3:"));
    debug_assert!(!nodes.is_empty());

    Ok(super::ValidatedClusterTopology {
        schema,
        cluster_id,
        config_epoch,
        state_root,
        algorithm_profile,
        quorum_nodes,
        nodes,
        topology_digest_blake3,
    })
}

fn parse_consensus(
    root: &std::collections::BTreeMap<String, super::syntax::NclValue>,
    node_count: usize,
) -> molten::failures::Result<(String, usize)> {
    let Some(value) = root.get("consensus") else {
        return Ok((String::from(molten::quorum::CONSENSUS_PROFILE_RAFT), node_count.clamp(1, 3)));
    };
    let super::syntax::NclValue::Record(map) = value else {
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
        Some(super::syntax::NclValue::String(profile)) => profile.clone(),
        Some(_) => {
            return Err(molten::failures::Failure::invalid_harness("consensus.algorithm_profile must be a string"));
        }
        None => String::from(molten::quorum::CONSENSUS_PROFILE_RAFT),
    };
    let quorum_nodes = match map.get("quorum_size") {
        Some(super::syntax::NclValue::Int(size)) => usize::try_from(*size).map_err(|_| {
            molten::failures::Failure::invalid_harness(format!(
                "consensus.quorum_size ({size}) must be within 1..={node_count}"
            ))
        })?,
        Some(_) => {
            return Err(molten::failures::Failure::invalid_harness("consensus.quorum_size must be a positive integer"));
        }
        None => node_count,
    };
    if quorum_nodes == 0 || quorum_nodes > node_count {
        return Err(molten::failures::Failure::invalid_harness(format!(
            "consensus.quorum_size ({quorum_nodes}) must be within 1..={node_count}"
        )));
    }
    debug_assert!(quorum_nodes >= 1 && quorum_nodes <= node_count);
    debug_assert!(!algorithm_profile.is_empty());
    Ok((algorithm_profile, quorum_nodes))
}

fn parse_nodes(
    root: &std::collections::BTreeMap<String, super::syntax::NclValue>,
) -> molten::failures::Result<Vec<super::TopologyNodeSpec>> {
    let Some(super::syntax::NclValue::List(items)) = root.get("nodes") else {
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
        validate_slug(FieldLabel("node.id"), &spec.id)?;
        if !seen.insert(spec.id.clone()) {
            return Err(molten::failures::Failure::invalid_harness(format!(
                "duplicate topology node id `{}`",
                spec.id
            )));
        }
        out.push(spec);
    }
    debug_assert_eq!(out.len(), seen.len());
    debug_assert!(!out.is_empty() && out.len() <= MAX_TOPOLOGY_NODES);
    Ok(out)
}

fn parse_single_node(item: &super::syntax::NclValue) -> molten::failures::Result<super::TopologyNodeSpec> {
    match item {
        super::syntax::NclValue::String(id) => Ok(super::TopologyNodeSpec {
            id: id.clone(),
            role: String::from("learner"),
            endpoint: None,
        }),
        super::syntax::NclValue::Record(rec) => {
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
                Some(super::syntax::NclValue::String(r)) => r.clone(),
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
                Some(super::syntax::NclValue::String(ep)) if !ep.trim().is_empty() => Some(ep.clone()),
                Some(_) => {
                    return Err(molten::failures::Failure::invalid_harness("topology node endpoint must be non-empty"));
                }
                None => None,
            };
            Ok(super::TopologyNodeSpec { id, role, endpoint })
        }
        super::syntax::NclValue::Int(_) | super::syntax::NclValue::Bool | super::syntax::NclValue::List(_) => {
            Err(molten::failures::Failure::invalid_harness("topology node must be a string or record"))
        }
    }
}

fn expect_string(
    map: &std::collections::BTreeMap<String, super::syntax::NclValue>,
    key: &str,
) -> molten::failures::Result<String> {
    match map.get(key) {
        Some(super::syntax::NclValue::String(value)) => Ok(value.clone()),
        Some(_) => Err(molten::failures::Failure::invalid_harness(format!("topology field `{key}` must be a string"))),
        None => Err(molten::failures::Failure::invalid_harness(format!("topology missing required field `{key}`"))),
    }
}

struct FieldLabel<'a>(&'a str);

fn validate_slug(field: FieldLabel<'_>, value: &str) -> molten::failures::Result<()> {
    let field = field.0;
    let has_valid_length = !value.is_empty() && value.len() <= 128;
    let has_path_hazard = value.starts_with('.') || value.contains("..");
    let has_valid_chars = value.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'));
    if !has_valid_length || has_path_hazard || !has_valid_chars {
        return Err(molten::failures::Failure::invalid_harness(format!("invalid topology {field} `{value}`")));
    }
    Ok(())
}
