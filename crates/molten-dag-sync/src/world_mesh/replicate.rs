//! Pure deterministic DAG projection, Raft-anchored world-mesh replication, and receipt
//! verification.

mod projection;
mod receipt;

use std::collections::BTreeMap;
use std::collections::BTreeSet;

use molten_core::dag_sync::DagGraph;
use preserves::IOValue;

use super::DedupeDeliveryOutcome;
use super::DedupeLedgerPort;
use super::EvidenceProofPort;
use super::LinearizableHeadAnchor;
use super::LinearizableHeadPort;
use super::MAX_MESH_ARTIFACTS;
use super::ReplicatedWorldArtifact;
use super::WORLD_MESH_REPLICATION_SCHEMA_V1;
use super::WorldArtifactKind;
use super::WorldMeshError;
use super::WorldMeshReplicationReceipt;
use super::model::validate_hex_64;
use super::model::validate_identifier;
use crate::CanonicalDagRecord;

struct DeliveryBuckets {
    replicated_digests: Vec<String>,
    early_cutoff_skipped_digests: Vec<String>,
    deduplicated_digests: Vec<String>,
}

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
    let (artifact_map, inventory_set) = projection::validate_and_index_artifacts(artifacts, local_inventory_digests)?;
    projection::validate_anchor_coverage(anchor, &artifact_map, &inventory_set)?;
    projection::build_dag_graph(&artifact_map)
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
/// Inputs for a single linearizable replication pass via [`replicate_world_mesh`].
pub struct SyncBatchInput<'a> {
    pub claimed_anchor: &'a LinearizableHeadAnchor,
    pub artifacts: &'a [ReplicatedWorldArtifact],
    pub local_inventory_digests: &'a [String],
}

/// Explicit effect ports required by [`replicate_world_mesh`].
pub struct SyncPorts<'a, H, E, D> {
    pub head: &'a mut H,
    pub evidence: &'a mut E,
    pub dedupe: &'a mut D,
}

// r[impl aspen.w9.dag_sync_raft_mesh]
pub fn replicate_world_mesh<H, E, D>(
    input: SyncBatchInput<'_>,
    ports: SyncPorts<'_, H, E, D>,
) -> Result<WorldMeshReplicationReceipt, WorldMeshError>
where
    H: LinearizableHeadPort,
    E: EvidenceProofPort,
    D: DedupeLedgerPort,
{
    input.claimed_anchor.validate()?;
    let observed_anchor = ports
        .head
        .observe_linearizable_head(&input.claimed_anchor.world_id, &input.claimed_anchor.branch_id)?;
    observed_anchor.validate()?;
    projection::enforce_linearizable_head(input.claimed_anchor, &observed_anchor)?;

    let (artifact_map, inventory_set) =
        projection::validate_and_index_artifacts(input.artifacts, input.local_inventory_digests)?;
    projection::validate_anchor_coverage(&observed_anchor, &artifact_map, &inventory_set)?;

    let verified_evidence_proof_digests = verify_evidence_proofs(&observed_anchor, &artifact_map, ports.evidence)?;
    let dag_root_refs = collect_dag_root_refs(&artifact_map)?;
    let buckets = deliver_artifacts(&observed_anchor, &artifact_map, &inventory_set, ports.dedupe)?;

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
        replicated_digests: buckets.replicated_digests,
        early_cutoff_skipped_digests: buckets.early_cutoff_skipped_digests,
        deduplicated_digests: buckets.deduplicated_digests,
        verified_evidence_proof_digests,
        receipt_digest: String::new(),
        canonical_record: CanonicalDagRecord {
            record_ref: String::new(),
            value: IOValue::symbol("pending"),
            bytes: Vec::new(),
        },
    };
    receipt.receipt_digest = receipt::compute_receipt_digest(&receipt);
    receipt.canonical_record = receipt::encode_canonical_receipt(&receipt)?;
    Ok(receipt)
}

fn verify_evidence_proofs<E: EvidenceProofPort>(
    observed_anchor: &LinearizableHeadAnchor,
    artifact_map: &BTreeMap<&str, &ReplicatedWorldArtifact>,
    evidence_port: &mut E,
) -> Result<Vec<String>, WorldMeshError> {
    let mut verified = Vec::new();
    for artifact in artifact_map.values() {
        if artifact.kind == WorldArtifactKind::DeriveWorldEvidenceProof {
            evidence_port.verify_evidence_proof(observed_anchor, artifact)?;
            if verified.len() >= MAX_MESH_ARTIFACTS {
                return Err(WorldMeshError::ArtifactCountExceeded {
                    count: verified.len().saturating_add(1),
                    max: MAX_MESH_ARTIFACTS,
                });
            }
            verified.push(artifact.digest.clone());
        }
    }
    if verified.is_empty() {
        return Err(WorldMeshError::MissingEvidenceProof);
    }
    Ok(verified)
}

fn collect_dag_root_refs(
    artifact_map: &BTreeMap<&str, &ReplicatedWorldArtifact>,
) -> Result<Vec<String>, WorldMeshError> {
    let dag_graph = projection::build_dag_graph(artifact_map)?;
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
    Ok(dag_root_refs)
}

fn deliver_artifacts<D: DedupeLedgerPort>(
    observed_anchor: &LinearizableHeadAnchor,
    artifact_map: &BTreeMap<&str, &ReplicatedWorldArtifact>,
    inventory_set: &BTreeSet<&str>,
    dedupe_port: &mut D,
) -> Result<DeliveryBuckets, WorldMeshError> {
    let mut buckets = DeliveryBuckets {
        replicated_digests: Vec::new(),
        early_cutoff_skipped_digests: Vec::new(),
        deduplicated_digests: Vec::new(),
    };
    for artifact in artifact_map.values() {
        if inventory_set.contains(artifact.digest.as_str()) {
            if buckets.early_cutoff_skipped_digests.len() >= MAX_MESH_ARTIFACTS {
                return Err(WorldMeshError::ArtifactCountExceeded {
                    count: buckets.early_cutoff_skipped_digests.len().saturating_add(1),
                    max: MAX_MESH_ARTIFACTS,
                });
            }
            buckets.early_cutoff_skipped_digests.push(artifact.digest.clone());
            continue;
        }
        match dedupe_port.record_artifact_delivery(observed_anchor, artifact)? {
            DedupeDeliveryOutcome::First => {
                if buckets.replicated_digests.len() >= MAX_MESH_ARTIFACTS {
                    return Err(WorldMeshError::ArtifactCountExceeded {
                        count: buckets.replicated_digests.len().saturating_add(1),
                        max: MAX_MESH_ARTIFACTS,
                    });
                }
                buckets.replicated_digests.push(artifact.digest.clone());
            }
            DedupeDeliveryOutcome::Duplicate => {
                if buckets.deduplicated_digests.len() >= MAX_MESH_ARTIFACTS {
                    return Err(WorldMeshError::ArtifactCountExceeded {
                        count: buckets.deduplicated_digests.len().saturating_add(1),
                        max: MAX_MESH_ARTIFACTS,
                    });
                }
                buckets.deduplicated_digests.push(artifact.digest.clone());
            }
        }
    }
    Ok(buckets)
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

    let expected_digest = receipt::compute_receipt_digest(receipt);
    if receipt.receipt_digest != expected_digest {
        return Err(WorldMeshError::ReceiptDigestMismatch {
            expected: expected_digest,
            actual: receipt.receipt_digest.clone(),
        });
    }
    let expected_record = receipt::encode_canonical_receipt(receipt)?;
    if receipt.canonical_record.bytes != expected_record.bytes
        || receipt.canonical_record.record_ref != expected_record.record_ref
    {
        return Err(WorldMeshError::CanonicalEncodingFailed {
            reason: "canonical Preserves record bytes or record_ref mismatch".to_string(),
        });
    }
    Ok(())
}
