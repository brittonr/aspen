//! Pure deterministic DAG projection, Raft-anchored world-mesh replication, and receipt
//! verification.

mod projection;
mod receipt;

use super::DedupeLedgerPort;
use super::EvidenceProofPort;
use super::LinearizableHeadPort;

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
pub fn project_bundle_graph(
    anchor: &super::LinearizableHeadAnchor,
    artifacts: &[super::ReplicatedArtifact],
    local_inventory_digests: &[String],
) -> Result<molten_core::dag_sync::PullGraph, super::ReplicationFailure> {
    anchor.validate()?;
    let (artifact_map, inventory_set) = projection::validate_and_index_artifacts(artifacts, local_inventory_digests)?;
    projection::validate_anchor_coverage(anchor, &artifact_map, &inventory_set)?;
    projection::build_transfer_graph(&artifact_map)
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
/// Returns exact [`ReplicationFailure`] variants on any validation, linearizability, proof, dedupe,
/// or bound violation.
/// Inputs for a single linearizable replication pass via [`execute_bundle_transfer`].
pub struct TransferBatchInput<'a> {
    pub claimed_anchor: &'a super::LinearizableHeadAnchor,
    pub artifacts: &'a [super::ReplicatedArtifact],
    pub local_inventory_digests: &'a [String],
}

/// Explicit effect ports required by [`execute_bundle_transfer`].
pub struct TransferPorts<'a, H, E, D> {
    pub head: &'a mut H,
    pub evidence: &'a mut E,
    pub dedupe: &'a mut D,
}

// r[impl aspen.w9.dag_sync_raft_mesh]
pub fn execute_bundle_transfer<H, E, D>(
    input: TransferBatchInput<'_>,
    ports: TransferPorts<'_, H, E, D>,
) -> Result<super::ReplicationReceipt, super::ReplicationFailure>
where
    H: LinearizableHeadPort,
    E: EvidenceProofPort,
    D: DedupeLedgerPort,
{
    input.claimed_anchor.validate()?;
    let observed_anchor = ports.head.observe_linearizable_head(super::HeadQuery {
        world_id: &input.claimed_anchor.world_id,
        branch_id: &input.claimed_anchor.branch_id,
    })?;
    observed_anchor.validate()?;
    projection::enforce_linearizable_head(input.claimed_anchor, &observed_anchor)?;

    let (artifact_map, inventory_set) =
        projection::validate_and_index_artifacts(input.artifacts, input.local_inventory_digests)?;
    projection::validate_anchor_coverage(&observed_anchor, &artifact_map, &inventory_set)?;

    let verified_evidence_proof_digests = verify_evidence_proofs(&observed_anchor, &artifact_map, ports.evidence)?;
    let dag_root_refs = collect_graph_root_refs(&artifact_map)?;
    let buckets = deliver_artifacts(&observed_anchor, &artifact_map, &inventory_set, ports.dedupe)?;

    let mut receipt = super::ReplicationReceipt {
        schema: super::WORLD_MESH_REPLICATION_SCHEMA_V1.to_string(),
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
        canonical_record: crate::CanonicalGraphEntry {
            record_ref: String::new(),
            value: preserves::IOValue::symbol("pending"),
            bytes: Vec::new(),
        },
    };
    receipt.receipt_digest = receipt::compute_proof_digest(&receipt);
    receipt.canonical_record = receipt::encode_canonical_proof(&receipt)?;
    debug_assert!(!receipt.receipt_digest.is_empty());
    debug_assert!(!receipt.verified_evidence_proof_digests.is_empty());
    Ok(receipt)
}

fn verify_evidence_proofs<E: EvidenceProofPort>(
    observed_anchor: &super::LinearizableHeadAnchor,
    artifact_map: &std::collections::BTreeMap<&str, &super::ReplicatedArtifact>,
    evidence_port: &mut E,
) -> Result<Vec<String>, super::ReplicationFailure> {
    let mut verified = Vec::new();
    for artifact in artifact_map.values() {
        if artifact.kind == super::ReplicatedArtifactKind::DeriveWorldEvidenceProof {
            evidence_port.verify_evidence_proof(observed_anchor, artifact)?;
            if verified.len() >= super::MAX_MESH_ARTIFACTS {
                return Err(super::ReplicationFailure::ArtifactCountExceeded {
                    count: verified.len().saturating_add(1),
                    max: super::MAX_MESH_ARTIFACTS,
                });
            }
            verified.push(artifact.digest.clone());
        }
    }
    if verified.is_empty() {
        return Err(super::ReplicationFailure::MissingEvidenceProof);
    }
    Ok(verified)
}

fn collect_graph_root_refs(
    artifact_map: &std::collections::BTreeMap<&str, &super::ReplicatedArtifact>,
) -> Result<Vec<String>, super::ReplicationFailure> {
    let dag_graph = projection::build_transfer_graph(artifact_map)?;
    if dag_graph.roots.len() > super::MAX_MESH_ARTIFACTS {
        return Err(super::ReplicationFailure::ArtifactCountExceeded {
            count: super::MAX_MESH_ARTIFACTS.saturating_add(1),
            max: super::MAX_MESH_ARTIFACTS,
        });
    }
    let mut dag_root_refs: Vec<String> =
        dag_graph.roots.iter().map(|root| root.root_ref.as_str().to_string()).collect();
    dag_root_refs.sort();
    Ok(dag_root_refs)
}

fn deliver_artifacts<D: DedupeLedgerPort>(
    observed_anchor: &super::LinearizableHeadAnchor,
    artifact_map: &std::collections::BTreeMap<&str, &super::ReplicatedArtifact>,
    inventory_set: &std::collections::BTreeSet<&str>,
    dedupe_port: &mut D,
) -> Result<DeliveryBuckets, super::ReplicationFailure> {
    let mut buckets = DeliveryBuckets {
        replicated_digests: Vec::new(),
        early_cutoff_skipped_digests: Vec::new(),
        deduplicated_digests: Vec::new(),
    };
    for artifact in artifact_map.values() {
        if inventory_set.contains(artifact.digest.as_str()) {
            if buckets.early_cutoff_skipped_digests.len() >= super::MAX_MESH_ARTIFACTS {
                return Err(super::ReplicationFailure::ArtifactCountExceeded {
                    count: buckets.early_cutoff_skipped_digests.len().saturating_add(1),
                    max: super::MAX_MESH_ARTIFACTS,
                });
            }
            buckets.early_cutoff_skipped_digests.push(artifact.digest.clone());
            continue;
        }
        match dedupe_port.record_artifact_delivery(observed_anchor, artifact)? {
            super::DedupeDeliveryOutcome::First => {
                if buckets.replicated_digests.len() >= super::MAX_MESH_ARTIFACTS {
                    return Err(super::ReplicationFailure::ArtifactCountExceeded {
                        count: buckets.replicated_digests.len().saturating_add(1),
                        max: super::MAX_MESH_ARTIFACTS,
                    });
                }
                buckets.replicated_digests.push(artifact.digest.clone());
            }
            super::DedupeDeliveryOutcome::Duplicate => {
                if buckets.deduplicated_digests.len() >= super::MAX_MESH_ARTIFACTS {
                    return Err(super::ReplicationFailure::ArtifactCountExceeded {
                        count: buckets.deduplicated_digests.len().saturating_add(1),
                        max: super::MAX_MESH_ARTIFACTS,
                    });
                }
                buckets.deduplicated_digests.push(artifact.digest.clone());
            }
        }
    }
    debug_assert_eq!(
        buckets
            .replicated_digests
            .len()
            .saturating_add(buckets.early_cutoff_skipped_digests.len())
            .saturating_add(buckets.deduplicated_digests.len()),
        artifact_map.len()
    );
    debug_assert!(buckets.replicated_digests.len() <= super::MAX_MESH_ARTIFACTS);
    Ok(buckets)
}

/// Fail-closed verification of a [`ReplicationReceipt`].
///
/// # Errors
/// Returns [`ReplicationFailure`] on schema drift, malformed digests, receipt digest mismatch, or
/// canonical Preserves byte/ref tampering.
pub fn verify_bundle_receipt(receipt: &super::ReplicationReceipt) -> Result<(), super::ReplicationFailure> {
    if receipt.schema != super::WORLD_MESH_REPLICATION_SCHEMA_V1 {
        return Err(super::ReplicationFailure::UnsupportedSchema {
            field: "world_mesh_receipt",
            schema: receipt.schema.clone(),
        });
    }
    super::model::validate_identifier(molten_preserves_shell::FieldLabel("world_id"), &receipt.world_id)?;
    super::model::validate_identifier(molten_preserves_shell::FieldLabel("branch_id"), &receipt.branch_id)?;
    if receipt.raft_term == 0 || receipt.raft_commit_index == 0 {
        return Err(super::ReplicationFailure::InvalidRaftCoordinates {
            term: receipt.raft_term,
            commit_index: receipt.raft_commit_index,
        });
    }
    super::model::validate_hex_64(molten_preserves_shell::FieldLabel("head_claim_digest"), &receipt.head_claim_digest)?;
    super::model::validate_hex_64(
        molten_preserves_shell::FieldLabel("head_commit_digest"),
        &receipt.head_commit_digest,
    )?;
    super::model::validate_hex_64(
        molten_preserves_shell::FieldLabel("prolly_root_digest"),
        &receipt.prolly_root_digest,
    )?;
    super::model::validate_hex_64(molten_preserves_shell::FieldLabel("receipt_digest"), &receipt.receipt_digest)?;
    if receipt.verified_evidence_proof_digests.is_empty() {
        return Err(super::ReplicationFailure::MissingEvidenceProof);
    }

    let expected_digest = receipt::compute_proof_digest(receipt);
    if receipt.receipt_digest != expected_digest {
        return Err(super::ReplicationFailure::ReceiptDigestMismatch {
            expected: expected_digest,
            actual: receipt.receipt_digest.clone(),
        });
    }
    let expected_record = receipt::encode_canonical_proof(receipt)?;
    if receipt.canonical_record.bytes != expected_record.bytes
        || receipt.canonical_record.record_ref != expected_record.record_ref
    {
        return Err(super::ReplicationFailure::CanonicalEncodingFailed {
            reason: "canonical Preserves record bytes or record_ref mismatch".to_string(),
        });
    }
    debug_assert_eq!(receipt.receipt_digest, expected_digest);
    debug_assert_eq!(receipt.canonical_record.record_ref, expected_record.record_ref);
    Ok(())
}
