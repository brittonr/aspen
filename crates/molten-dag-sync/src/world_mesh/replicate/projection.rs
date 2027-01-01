const WORLD_MESH_SCHEMA_CONTEXT: &str = "onixresearch.molten.dag-sync.world-mesh-schema.v1";

pub(super) fn enforce_linearizable_head(
    claimed: &super::super::LinearizableHeadAnchor,
    observed: &super::super::LinearizableHeadAnchor,
) -> Result<(), super::super::WorldMeshError> {
    if claimed.world_id != observed.world_id {
        return Err(super::super::WorldMeshError::HeadLinearizabilityMismatch {
            field: "world_id",
            claimed: claimed.world_id.clone(),
            observed: observed.world_id.clone(),
        });
    }
    if claimed.branch_id != observed.branch_id {
        return Err(super::super::WorldMeshError::HeadLinearizabilityMismatch {
            field: "branch_id",
            claimed: claimed.branch_id.clone(),
            observed: observed.branch_id.clone(),
        });
    }
    if claimed.raft_term < observed.raft_term {
        return Err(super::super::WorldMeshError::StaleRaftTerm {
            claimed_term: claimed.raft_term,
            linearizable_term: observed.raft_term,
        });
    }
    if claimed.raft_term > observed.raft_term {
        return Err(super::super::WorldMeshError::HeadLinearizabilityMismatch {
            field: "raft_term",
            claimed: claimed.raft_term.to_string(),
            observed: observed.raft_term.to_string(),
        });
    }
    if claimed.raft_commit_index < observed.raft_commit_index {
        return Err(super::super::WorldMeshError::StaleRaftCommitIndex {
            claimed_index: claimed.raft_commit_index,
            linearizable_index: observed.raft_commit_index,
        });
    }
    if claimed.raft_commit_index > observed.raft_commit_index {
        return Err(super::super::WorldMeshError::HeadLinearizabilityMismatch {
            field: "raft_commit_index",
            claimed: claimed.raft_commit_index.to_string(),
            observed: observed.raft_commit_index.to_string(),
        });
    }
    if claimed.head_commit_digest != observed.head_commit_digest {
        return Err(super::super::WorldMeshError::HeadLinearizabilityMismatch {
            field: "head_commit_digest",
            claimed: claimed.head_commit_digest.clone(),
            observed: observed.head_commit_digest.clone(),
        });
    }
    if claimed.prolly_root_digest != observed.prolly_root_digest {
        return Err(super::super::WorldMeshError::HeadLinearizabilityMismatch {
            field: "prolly_root_digest",
            claimed: claimed.prolly_root_digest.clone(),
            observed: observed.prolly_root_digest.clone(),
        });
    }
    if claimed.claim_digest != observed.claim_digest {
        return Err(super::super::WorldMeshError::HeadLinearizabilityMismatch {
            field: "claim_digest",
            claimed: claimed.claim_digest.clone(),
            observed: observed.claim_digest.clone(),
        });
    }
    Ok(())
}

pub(super) fn validate_and_index_artifacts<'a>(
    artifacts: &'a [super::super::ReplicatedWorldArtifact],
    local_inventory_digests: &'a [String],
) -> Result<
    (
        std::collections::BTreeMap<&'a str, &'a super::super::ReplicatedWorldArtifact>,
        std::collections::BTreeSet<&'a str>,
    ),
    super::super::WorldMeshError,
> {
    if artifacts.is_empty() {
        return Err(super::super::WorldMeshError::EmptyArtifactSet);
    }
    if artifacts.len() > super::super::MAX_MESH_ARTIFACTS {
        return Err(super::super::WorldMeshError::ArtifactCountExceeded {
            count: artifacts.len(),
            max: super::super::MAX_MESH_ARTIFACTS,
        });
    }
    if local_inventory_digests.len() > super::super::MAX_LOCAL_INVENTORY_DIGESTS {
        return Err(super::super::WorldMeshError::InventoryCountExceeded {
            count: local_inventory_digests.len(),
            max: super::super::MAX_LOCAL_INVENTORY_DIGESTS,
        });
    }

    let mut inventory_set = std::collections::BTreeSet::new();
    for digest in local_inventory_digests {
        super::super::model::validate_hex_64("local_inventory_digest", digest)?;
        inventory_set.insert(digest.as_str());
    }

    let mut artifact_map = std::collections::BTreeMap::new();
    for artifact in artifacts {
        artifact.validate()?;
        if artifact_map.insert(artifact.digest.as_str(), artifact).is_some() {
            return Err(super::super::WorldMeshError::DuplicateArtifactDigest {
                digest: artifact.digest.clone(),
            });
        }
    }

    for artifact in artifact_map.values() {
        for parent in &artifact.parent_digests {
            if !artifact_map.contains_key(parent.as_str()) && !inventory_set.contains(parent.as_str()) {
                return Err(super::super::WorldMeshError::DanglingParentRef {
                    artifact_digest: artifact.digest.clone(),
                    parent_digest: parent.clone(),
                });
            }
        }
    }

    Ok((artifact_map, inventory_set))
}

pub(super) fn validate_anchor_coverage(
    anchor: &super::super::LinearizableHeadAnchor,
    artifact_map: &std::collections::BTreeMap<&str, &super::super::ReplicatedWorldArtifact>,
    inventory_set: &std::collections::BTreeSet<&str>,
) -> Result<(), super::super::WorldMeshError> {
    let has_commit = artifact_map
        .get(anchor.head_commit_digest.as_str())
        .is_some_and(|artifact| artifact.kind == super::super::WorldArtifactKind::WorldCommit)
        || inventory_set.contains(anchor.head_commit_digest.as_str());
    if !has_commit {
        return Err(super::super::WorldMeshError::MissingAnchoredWorldCommit {
            head_commit_digest: anchor.head_commit_digest.clone(),
        });
    }

    let has_prolly = artifact_map
        .get(anchor.prolly_root_digest.as_str())
        .is_some_and(|artifact| artifact.kind == super::super::WorldArtifactKind::ProllySubtree)
        || inventory_set.contains(anchor.prolly_root_digest.as_str());
    if !has_prolly {
        return Err(super::super::WorldMeshError::MissingAnchoredProllyRoot {
            prolly_root_digest: anchor.prolly_root_digest.clone(),
        });
    }

    Ok(())
}

pub(super) fn build_dag_graph(
    artifact_map: &std::collections::BTreeMap<&str, &super::super::ReplicatedWorldArtifact>,
) -> Result<molten_core::dag_sync::PullGraph, super::super::WorldMeshError> {
    let mut nodes = Vec::new();
    let mut roots = Vec::new();
    for artifact in artifact_map.values() {
        let ref_str = format!("blake3:{}", artifact.digest);
        let node_ref = molten_core::dag_sync::DagNodeRef::new(ref_str.clone()).map_err(|err| {
            super::super::WorldMeshError::DagProjectionFailed {
                reason: format!("{err:?}"),
            }
        })?;
        let payload_ref = molten_core::dag_sync::DagContentRef::new(ref_str.clone()).map_err(|err| {
            super::super::WorldMeshError::DagProjectionFailed {
                reason: format!("{err:?}"),
            }
        })?;
        let schema_ref = derived_schema_ref(&artifact.schema_id)?;
        let edges = build_artifact_edges(artifact, artifact_map)?;

        if nodes.len() >= super::super::MAX_MESH_ARTIFACTS {
            return Err(super::super::WorldMeshError::ArtifactCountExceeded {
                count: nodes.len().saturating_add(1),
                max: super::super::MAX_MESH_ARTIFACTS,
            });
        }
        nodes.push(molten_core::dag_sync::GraphNode {
            node_ref: node_ref.clone(),
            schema_ref: schema_ref.clone(),
            payload_ref: Some(payload_ref),
            encoded_bytes: artifact.encoded_bytes,
            edges,
        });

        if matches!(
            artifact.kind,
            super::super::WorldArtifactKind::WorldCommit | super::super::WorldArtifactKind::DeriveWorldEvidenceProof
        ) {
            if roots.len() >= super::super::MAX_MESH_ARTIFACTS {
                return Err(super::super::WorldMeshError::ArtifactCountExceeded {
                    count: roots.len().saturating_add(1),
                    max: super::super::MAX_MESH_ARTIFACTS,
                });
            }
            let root_ref = molten_core::dag_sync::DagRootRef::new(ref_str).map_err(|err| {
                super::super::WorldMeshError::DagProjectionFailed {
                    reason: format!("{err:?}"),
                }
            })?;
            roots.push(molten_core::dag_sync::GraphRoot {
                root_ref,
                domain: format!("molten-world-mesh-{}", artifact.kind.as_str()),
                node_ref,
                schema_ref,
            });
        }
    }
    Ok(molten_core::dag_sync::PullGraph { roots, nodes })
}

fn build_artifact_edges(
    artifact: &super::super::ReplicatedWorldArtifact,
    artifact_map: &std::collections::BTreeMap<&str, &super::super::ReplicatedWorldArtifact>,
) -> Result<Vec<molten_core::dag_sync::GraphEdge>, super::super::WorldMeshError> {
    let mut edges = Vec::new();
    for parent in &artifact.parent_digests {
        if !artifact_map.contains_key(parent.as_str()) {
            continue;
        }
        if edges.len() >= super::super::MAX_ARTIFACT_PARENTS {
            return Err(super::super::WorldMeshError::ParentCountExceeded {
                artifact_digest: artifact.digest.clone(),
                count: edges.len().saturating_add(1),
                max: super::super::MAX_ARTIFACT_PARENTS,
            });
        }
        let target = molten_core::dag_sync::DagNodeRef::new(format!("blake3:{parent}")).map_err(|err| {
            super::super::WorldMeshError::DagProjectionFailed {
                reason: format!("{err:?}"),
            }
        })?;
        edges.push(molten_core::dag_sync::GraphEdge {
            kind: molten_core::dag_sync::GraphEdgeKind::Dependency,
            target,
        });
    }
    edges.sort();
    Ok(edges)
}

fn derived_schema_ref(schema_id: &str) -> Result<molten_core::dag_sync::DagSchemaRef, super::super::WorldMeshError> {
    let mut hasher = blake3::Hasher::new_derive_key(WORLD_MESH_SCHEMA_CONTEXT);
    super::super::model::update_field(&mut hasher, schema_id.as_bytes());
    let digest = format!("blake3:{}", hasher.finalize().to_hex());
    molten_core::dag_sync::DagSchemaRef::new(digest).map_err(|err| super::super::WorldMeshError::DagProjectionFailed {
        reason: format!("{err:?}"),
    })
}
