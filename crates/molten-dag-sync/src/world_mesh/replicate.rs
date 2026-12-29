//! Pure deterministic DAG projection, Raft-anchored world-mesh replication, and receipt
//! verification.

use std::collections::BTreeMap;
use std::collections::BTreeSet;

use molten_core::dag_sync::DagContentRef;
use molten_core::dag_sync::DagEdge;
use molten_core::dag_sync::DagEdgeKind;
use molten_core::dag_sync::DagGraph;
use molten_core::dag_sync::DagNode;
use molten_core::dag_sync::DagNodeRef;
use molten_core::dag_sync::DagRoot;
use molten_core::dag_sync::DagRootRef;
use molten_core::dag_sync::DagSchemaRef;
use preserves::IOValue;

use super::DedupeDeliveryOutcome;
use super::DedupeLedgerPort;
use super::EvidenceProofPort;
use super::LinearizableHeadAnchor;
use super::LinearizableHeadPort;
use super::MAX_LOCAL_INVENTORY_DIGESTS;
use super::MAX_MESH_ARTIFACTS;
use super::ReplicatedWorldArtifact;
use super::WORLD_MESH_DOMAIN_V1;
use super::WORLD_MESH_RECEIPT_RECORD;
use super::WORLD_MESH_REPLICATION_SCHEMA_V1;
use super::WorldArtifactKind;
use super::WorldMeshError;
use super::WorldMeshReplicationReceipt;
use super::model::update_field;
use super::model::validate_hex_64;
use super::model::validate_identifier;
use crate::CanonicalDagRecord;

const WORLD_MESH_SCHEMA_CONTEXT: &str = "onixresearch.molten.dag-sync.world-mesh-schema.v1";
const WORLD_MESH_PRESERVES_CONTEXT: &str = "onixresearch.molten.dag-sync.world-mesh-receipt.v1";
const MAX_WORLD_MESH_RECEIPT_BYTES: usize = 1_048_576;

/// Project a Raft-anchored set of world commits, Prolly subtrees, and Derive-the-World evidence
/// proofs into a canonical [`DagGraph`] for `molten-dag-sync`.
///
/// Order-independent across `artifacts` (canonicalized by BLAKE3 digest).
///
/// # Errors
/// Fails closed on invalid anchor/artifacts, duplicate digests, dangling parent references, or
/// bound violations.
// r[impl aspen.w9.dag_sync_raft_mesh]
pub fn project_world_mesh_dag(
    anchor: &LinearizableHeadAnchor,
    artifacts: &[ReplicatedWorldArtifact],
    local_inventory_digests: &[String],
) -> Result<DagGraph, WorldMeshError> {
    anchor.validate()?;
    let (artifact_map, inventory_set) = validate_and_index_artifacts(artifacts, local_inventory_digests)?;
    validate_anchor_coverage(anchor, &artifact_map, &inventory_set)?;
    build_dag_graph(&artifact_map)
}

/// Replicate world commits, Prolly subtrees, and Derive-the-World evidence proofs anchored to an
/// independently observed linearizable Raft head descriptor.
///
/// Guarantees:
/// - Independent head verification via [`LinearizableHeadPort`] (rejects stale term, stale commit
///   index, or diverging head/Prolly/claim digests fail-closed).
/// - Independent evidence proof verification via [`EvidenceProofPort`].
/// - Subtree BLAKE3 early cutoff for artifacts already present in `local_inventory_digests`.
/// - Delivery idempotency via [`DedupeLedgerPort`].
/// - 100% deterministic, order-independent canonical Preserves receipt and BLAKE3 digest.
///
/// # Errors
/// Returns exact [`WorldMeshError`] variants on any validation, linearizability, proof, dedupe,
/// or bound violation.
// r[impl aspen.w9.dag_sync_raft_mesh]
pub fn replicate_world_mesh<H, E, D>(
    claimed_anchor: &LinearizableHeadAnchor,
    artifacts: &[ReplicatedWorldArtifact],
    local_inventory_digests: &[String],
    head_port: &mut H,
    evidence_port: &mut E,
    dedupe_port: &mut D,
) -> Result<WorldMeshReplicationReceipt, WorldMeshError>
where
    H: LinearizableHeadPort,
    E: EvidenceProofPort,
    D: DedupeLedgerPort,
{
    claimed_anchor.validate()?;
    let observed_anchor = head_port.observe_linearizable_head(&claimed_anchor.world_id, &claimed_anchor.branch_id)?;
    observed_anchor.validate()?;
    enforce_linearizable_head(claimed_anchor, &observed_anchor)?;

    let (artifact_map, inventory_set) = validate_and_index_artifacts(artifacts, local_inventory_digests)?;
    validate_anchor_coverage(&observed_anchor, &artifact_map, &inventory_set)?;

    let mut verified_evidence_proof_digests = Vec::new();
    for artifact in artifact_map.values() {
        if artifact.kind == WorldArtifactKind::DeriveWorldEvidenceProof {
            evidence_port.verify_evidence_proof(&observed_anchor, artifact)?;
            if verified_evidence_proof_digests.len() >= MAX_MESH_ARTIFACTS {
                return Err(WorldMeshError::ArtifactCountExceeded {
                    count: verified_evidence_proof_digests.len().saturating_add(1),
                    max: MAX_MESH_ARTIFACTS,
                });
            }
            verified_evidence_proof_digests.push(artifact.digest.clone());
        }
    }
    if verified_evidence_proof_digests.is_empty() {
        return Err(WorldMeshError::MissingEvidenceProof);
    }

    let dag_graph = build_dag_graph(&artifact_map)?;
    let mut dag_root_refs = Vec::new();
    for root in &dag_graph.roots {
        if dag_root_refs.len() >= MAX_MESH_ARTIFACTS {
            return Err(WorldMeshError::ArtifactCountExceeded {
                count: dag_root_refs.len().saturating_add(1),
                max: MAX_MESH_ARTIFACTS,
            });
        }
        dag_root_refs.push(root.root_ref.as_str().to_string());
    }
    dag_root_refs.sort();

    let mut replicated_digests = Vec::new();
    let mut early_cutoff_skipped_digests = Vec::new();
    let mut deduplicated_digests = Vec::new();

    for artifact in artifact_map.values() {
        if inventory_set.contains(artifact.digest.as_str()) {
            if early_cutoff_skipped_digests.len() >= MAX_MESH_ARTIFACTS {
                return Err(WorldMeshError::ArtifactCountExceeded {
                    count: early_cutoff_skipped_digests.len().saturating_add(1),
                    max: MAX_MESH_ARTIFACTS,
                });
            }
            early_cutoff_skipped_digests.push(artifact.digest.clone());
            continue;
        }
        match dedupe_port.record_artifact_delivery(&observed_anchor, artifact)? {
            DedupeDeliveryOutcome::First => {
                if replicated_digests.len() >= MAX_MESH_ARTIFACTS {
                    return Err(WorldMeshError::ArtifactCountExceeded {
                        count: replicated_digests.len().saturating_add(1),
                        max: MAX_MESH_ARTIFACTS,
                    });
                }
                replicated_digests.push(artifact.digest.clone());
            }
            DedupeDeliveryOutcome::Duplicate => {
                if deduplicated_digests.len() >= MAX_MESH_ARTIFACTS {
                    return Err(WorldMeshError::ArtifactCountExceeded {
                        count: deduplicated_digests.len().saturating_add(1),
                        max: MAX_MESH_ARTIFACTS,
                    });
                }
                deduplicated_digests.push(artifact.digest.clone());
            }
        }
    }

    let mut receipt = WorldMeshReplicationReceipt {
        schema: WORLD_MESH_REPLICATION_SCHEMA_V1.to_string(),
        world_id: observed_anchor.world_id.clone(),
        branch_id: observed_anchor.branch_id.clone(),
        raft_term: observed_anchor.raft_term,
        raft_commit_index: observed_anchor.raft_commit_index,
        head_claim_digest: observed_anchor.claim_digest.clone(),
        head_commit_digest: observed_anchor.head_commit_digest.clone(),
        prolly_root_digest: observed_anchor.prolly_root_digest.clone(),
        dag_root_refs,
        replicated_digests,
        early_cutoff_skipped_digests,
        deduplicated_digests,
        verified_evidence_proof_digests,
        receipt_digest: String::new(),
        canonical_record: CanonicalDagRecord {
            record_ref: String::new(),
            value: IOValue::symbol("pending"),
            bytes: Vec::new(),
        },
    };
    receipt.receipt_digest = compute_receipt_digest(&receipt);
    receipt.canonical_record = encode_canonical_receipt(&receipt)?;
    Ok(receipt)
}

/// Fail-closed verification of a [`WorldMeshReplicationReceipt`].
///
/// # Errors
/// Returns [`WorldMeshError`] on schema drift, malformed digests, receipt digest mismatch, or
/// canonical Preserves byte/ref tampering.
pub fn verify_world_mesh_receipt(receipt: &WorldMeshReplicationReceipt) -> Result<(), WorldMeshError> {
    if receipt.schema != WORLD_MESH_REPLICATION_SCHEMA_V1 {
        return Err(WorldMeshError::UnsupportedSchema {
            field: "world_mesh_receipt",
            schema: receipt.schema.clone(),
        });
    }
    validate_identifier("world_id", &receipt.world_id)?;
    validate_identifier("branch_id", &receipt.branch_id)?;
    if receipt.raft_term == 0 || receipt.raft_commit_index == 0 {
        return Err(WorldMeshError::InvalidRaftCoordinates {
            term: receipt.raft_term,
            commit_index: receipt.raft_commit_index,
        });
    }
    validate_hex_64("head_claim_digest", &receipt.head_claim_digest)?;
    validate_hex_64("head_commit_digest", &receipt.head_commit_digest)?;
    validate_hex_64("prolly_root_digest", &receipt.prolly_root_digest)?;
    validate_hex_64("receipt_digest", &receipt.receipt_digest)?;
    if receipt.verified_evidence_proof_digests.is_empty() {
        return Err(WorldMeshError::MissingEvidenceProof);
    }

    let expected_digest = compute_receipt_digest(receipt);
    if receipt.receipt_digest != expected_digest {
        return Err(WorldMeshError::ReceiptDigestMismatch {
            expected: expected_digest,
            actual: receipt.receipt_digest.clone(),
        });
    }
    let expected_record = encode_canonical_receipt(receipt)?;
    if receipt.canonical_record.bytes != expected_record.bytes
        || receipt.canonical_record.record_ref != expected_record.record_ref
    {
        return Err(WorldMeshError::CanonicalEncodingFailed {
            reason: "canonical Preserves record bytes or record_ref mismatch".to_string(),
        });
    }
    Ok(())
}

fn enforce_linearizable_head(
    claimed: &LinearizableHeadAnchor,
    observed: &LinearizableHeadAnchor,
) -> Result<(), WorldMeshError> {
    if claimed.world_id != observed.world_id {
        return Err(WorldMeshError::HeadLinearizabilityMismatch {
            field: "world_id",
            claimed: claimed.world_id.clone(),
            observed: observed.world_id.clone(),
        });
    }
    if claimed.branch_id != observed.branch_id {
        return Err(WorldMeshError::HeadLinearizabilityMismatch {
            field: "branch_id",
            claimed: claimed.branch_id.clone(),
            observed: observed.branch_id.clone(),
        });
    }
    if claimed.raft_term < observed.raft_term {
        return Err(WorldMeshError::StaleRaftTerm {
            claimed_term: claimed.raft_term,
            linearizable_term: observed.raft_term,
        });
    }
    if claimed.raft_term > observed.raft_term {
        return Err(WorldMeshError::HeadLinearizabilityMismatch {
            field: "raft_term",
            claimed: claimed.raft_term.to_string(),
            observed: observed.raft_term.to_string(),
        });
    }
    if claimed.raft_commit_index < observed.raft_commit_index {
        return Err(WorldMeshError::StaleRaftCommitIndex {
            claimed_index: claimed.raft_commit_index,
            linearizable_index: observed.raft_commit_index,
        });
    }
    if claimed.raft_commit_index > observed.raft_commit_index {
        return Err(WorldMeshError::HeadLinearizabilityMismatch {
            field: "raft_commit_index",
            claimed: claimed.raft_commit_index.to_string(),
            observed: observed.raft_commit_index.to_string(),
        });
    }
    if claimed.head_commit_digest != observed.head_commit_digest {
        return Err(WorldMeshError::HeadLinearizabilityMismatch {
            field: "head_commit_digest",
            claimed: claimed.head_commit_digest.clone(),
            observed: observed.head_commit_digest.clone(),
        });
    }
    if claimed.prolly_root_digest != observed.prolly_root_digest {
        return Err(WorldMeshError::HeadLinearizabilityMismatch {
            field: "prolly_root_digest",
            claimed: claimed.prolly_root_digest.clone(),
            observed: observed.prolly_root_digest.clone(),
        });
    }
    if claimed.claim_digest != observed.claim_digest {
        return Err(WorldMeshError::HeadLinearizabilityMismatch {
            field: "claim_digest",
            claimed: claimed.claim_digest.clone(),
            observed: observed.claim_digest.clone(),
        });
    }
    Ok(())
}

fn validate_and_index_artifacts<'a>(
    artifacts: &'a [ReplicatedWorldArtifact],
    local_inventory_digests: &'a [String],
) -> Result<(BTreeMap<&'a str, &'a ReplicatedWorldArtifact>, BTreeSet<&'a str>), WorldMeshError> {
    if artifacts.is_empty() {
        return Err(WorldMeshError::EmptyArtifactSet);
    }
    if artifacts.len() > MAX_MESH_ARTIFACTS {
        return Err(WorldMeshError::ArtifactCountExceeded {
            count: artifacts.len(),
            max: MAX_MESH_ARTIFACTS,
        });
    }
    if local_inventory_digests.len() > MAX_LOCAL_INVENTORY_DIGESTS {
        return Err(WorldMeshError::InventoryCountExceeded {
            count: local_inventory_digests.len(),
            max: MAX_LOCAL_INVENTORY_DIGESTS,
        });
    }

    let mut inventory_set = BTreeSet::new();
    for digest in local_inventory_digests {
        validate_hex_64("local_inventory_digest", digest)?;
        inventory_set.insert(digest.as_str());
    }

    let mut artifact_map = BTreeMap::new();
    for artifact in artifacts {
        artifact.validate()?;
        if artifact_map.insert(artifact.digest.as_str(), artifact).is_some() {
            return Err(WorldMeshError::DuplicateArtifactDigest {
                digest: artifact.digest.clone(),
            });
        }
    }

    for artifact in artifact_map.values() {
        for parent in &artifact.parent_digests {
            if !artifact_map.contains_key(parent.as_str()) && !inventory_set.contains(parent.as_str()) {
                return Err(WorldMeshError::DanglingParentRef {
                    artifact_digest: artifact.digest.clone(),
                    parent_digest: parent.clone(),
                });
            }
        }
    }

    Ok((artifact_map, inventory_set))
}

fn validate_anchor_coverage(
    anchor: &LinearizableHeadAnchor,
    artifact_map: &BTreeMap<&str, &ReplicatedWorldArtifact>,
    inventory_set: &BTreeSet<&str>,
) -> Result<(), WorldMeshError> {
    let has_commit = artifact_map
        .get(anchor.head_commit_digest.as_str())
        .is_some_and(|artifact| artifact.kind == WorldArtifactKind::WorldCommit)
        || inventory_set.contains(anchor.head_commit_digest.as_str());
    if !has_commit {
        return Err(WorldMeshError::MissingAnchoredWorldCommit {
            head_commit_digest: anchor.head_commit_digest.clone(),
        });
    }

    let has_prolly = artifact_map
        .get(anchor.prolly_root_digest.as_str())
        .is_some_and(|artifact| artifact.kind == WorldArtifactKind::ProllySubtree)
        || inventory_set.contains(anchor.prolly_root_digest.as_str());
    if !has_prolly {
        return Err(WorldMeshError::MissingAnchoredProllyRoot {
            prolly_root_digest: anchor.prolly_root_digest.clone(),
        });
    }

    Ok(())
}

fn build_dag_graph(artifact_map: &BTreeMap<&str, &ReplicatedWorldArtifact>) -> Result<DagGraph, WorldMeshError> {
    let mut nodes = Vec::new();
    let mut roots = Vec::new();
    for artifact in artifact_map.values() {
        let ref_str = format!("blake3:{}", artifact.digest);
        let node_ref = DagNodeRef::new(ref_str.clone()).map_err(|err| WorldMeshError::DagProjectionFailed {
            reason: format!("{err:?}"),
        })?;
        let payload_ref = DagContentRef::new(ref_str.clone()).map_err(|err| WorldMeshError::DagProjectionFailed {
            reason: format!("{err:?}"),
        })?;
        let schema_ref = derived_schema_ref(&artifact.schema_id)?;

        let mut edges = Vec::new();
        for parent in &artifact.parent_digests {
            if !artifact_map.contains_key(parent.as_str()) {
                continue;
            }
            if edges.len() >= super::MAX_ARTIFACT_PARENTS {
                return Err(WorldMeshError::ParentCountExceeded {
                    artifact_digest: artifact.digest.clone(),
                    count: edges.len().saturating_add(1),
                    max: super::MAX_ARTIFACT_PARENTS,
                });
            }
            let target =
                DagNodeRef::new(format!("blake3:{parent}")).map_err(|err| WorldMeshError::DagProjectionFailed {
                    reason: format!("{err:?}"),
                })?;
            edges.push(DagEdge {
                kind: DagEdgeKind::Dependency,
                target,
            });
        }
        edges.sort();

        if nodes.len() >= MAX_MESH_ARTIFACTS {
            return Err(WorldMeshError::ArtifactCountExceeded {
                count: nodes.len().saturating_add(1),
                max: MAX_MESH_ARTIFACTS,
            });
        }
        nodes.push(DagNode {
            node_ref: node_ref.clone(),
            schema_ref: schema_ref.clone(),
            payload_ref: Some(payload_ref),
            encoded_bytes: artifact.encoded_bytes,
            edges,
        });

        if matches!(artifact.kind, WorldArtifactKind::WorldCommit | WorldArtifactKind::DeriveWorldEvidenceProof) {
            if roots.len() >= MAX_MESH_ARTIFACTS {
                return Err(WorldMeshError::ArtifactCountExceeded {
                    count: roots.len().saturating_add(1),
                    max: MAX_MESH_ARTIFACTS,
                });
            }
            let root_ref = DagRootRef::new(ref_str).map_err(|err| WorldMeshError::DagProjectionFailed {
                reason: format!("{err:?}"),
            })?;
            roots.push(DagRoot {
                root_ref,
                domain: format!("molten-world-mesh-{}", artifact.kind.as_str()),
                node_ref,
                schema_ref,
            });
        }
    }
    Ok(DagGraph { roots, nodes })
}

fn derived_schema_ref(schema_id: &str) -> Result<DagSchemaRef, WorldMeshError> {
    let mut hasher = blake3::Hasher::new_derive_key(WORLD_MESH_SCHEMA_CONTEXT);
    update_field(&mut hasher, schema_id.as_bytes());
    let digest = format!("blake3:{}", hasher.finalize().to_hex());
    DagSchemaRef::new(digest).map_err(|err| WorldMeshError::DagProjectionFailed {
        reason: format!("{err:?}"),
    })
}

fn compute_receipt_digest(receipt: &WorldMeshReplicationReceipt) -> String {
    let mut hasher = blake3::Hasher::new_derive_key(WORLD_MESH_DOMAIN_V1);
    update_field(&mut hasher, receipt.schema.as_bytes());
    update_field(&mut hasher, receipt.world_id.as_bytes());
    update_field(&mut hasher, receipt.branch_id.as_bytes());
    hasher.update(&receipt.raft_term.to_be_bytes());
    hasher.update(&receipt.raft_commit_index.to_be_bytes());
    update_field(&mut hasher, receipt.head_claim_digest.as_bytes());
    update_field(&mut hasher, receipt.head_commit_digest.as_bytes());
    update_field(&mut hasher, receipt.prolly_root_digest.as_bytes());
    hash_string_slice(&mut hasher, &receipt.dag_root_refs);
    hash_string_slice(&mut hasher, &receipt.replicated_digests);
    hash_string_slice(&mut hasher, &receipt.early_cutoff_skipped_digests);
    hash_string_slice(&mut hasher, &receipt.deduplicated_digests);
    hash_string_slice(&mut hasher, &receipt.verified_evidence_proof_digests);
    hasher.finalize().to_hex().to_string()
}

fn hash_string_slice(hasher: &mut blake3::Hasher, items: &[String]) {
    hasher.update(&(items.len() as u64).to_be_bytes());
    for item in items {
        update_field(hasher, item.as_bytes());
    }
}

fn encode_canonical_receipt(receipt: &WorldMeshReplicationReceipt) -> Result<CanonicalDagRecord, WorldMeshError> {
    let value = molten_preserves_shell::record(WORLD_MESH_RECEIPT_RECORD, vec![
        field("schema", molten_preserves_shell::string(&receipt.schema)),
        field("world-id", molten_preserves_shell::string(&receipt.world_id)),
        field("branch-id", molten_preserves_shell::string(&receipt.branch_id)),
        field("raft-term", IOValue::new(receipt.raft_term)),
        field("raft-commit-index", IOValue::new(receipt.raft_commit_index)),
        field("head-claim-digest", molten_preserves_shell::string(&receipt.head_claim_digest)),
        field("head-commit-digest", molten_preserves_shell::string(&receipt.head_commit_digest)),
        field("prolly-root-digest", molten_preserves_shell::string(&receipt.prolly_root_digest)),
        field("dag-root-refs", string_seq(&receipt.dag_root_refs)),
        field("replicated-digests", string_seq(&receipt.replicated_digests)),
        field("early-cutoff-skipped-digests", string_seq(&receipt.early_cutoff_skipped_digests)),
        field("deduplicated-digests", string_seq(&receipt.deduplicated_digests)),
        field("verified-evidence-proof-digests", string_seq(&receipt.verified_evidence_proof_digests)),
        field("receipt-digest", molten_preserves_shell::string(&receipt.receipt_digest)),
    ]);
    molten_preserves_shell::bounded_keyed_canonical_preserves_record(
        WORLD_MESH_PRESERVES_CONTEXT,
        WORLD_MESH_RECEIPT_RECORD,
        value,
        Some(MAX_WORLD_MESH_RECEIPT_BYTES),
    )
    .map_err(|err| WorldMeshError::CanonicalEncodingFailed {
        reason: err.to_string(),
    })
}

fn field(name: &'static str, value: IOValue) -> IOValue {
    molten_preserves_shell::record(name, vec![value])
}

fn string_seq(items: &[String]) -> IOValue {
    IOValue::new(items.iter().map(molten_preserves_shell::string).collect::<Vec<_>>())
}
