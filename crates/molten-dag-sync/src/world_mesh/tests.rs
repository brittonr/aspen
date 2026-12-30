//! Positive and negative conformance tests for `r[aspen.w9.dag_sync_raft_mesh]`.

mod helpers;

use std::collections::BTreeSet;

use helpers::MockDedupePort;
use helpers::MockEvidencePort;
use helpers::MockHeadPort;
use helpers::fixture_anchor;
use helpers::fixture_artifacts;
use helpers::hex_digest;

use super::LinearizableHeadAnchor;
use super::LinearizableHeadAnchorInput;
use super::MAX_ARTIFACT_PARENTS;
use super::MAX_MESH_ARTIFACTS;
use super::ReplicatedWorldArtifact;
use super::WorldArtifactKind;
use super::WorldMeshError;
use super::project_world_mesh_dag;
use super::replicate_world_mesh;
use super::verify_world_mesh_receipt;

#[test]
// r[verify aspen.w9.dag_sync_raft_mesh]
fn replicates_deterministically_with_early_cutoff_dedupe_and_verified_receipt() -> Result<(), WorldMeshError> {
    let anchor = fixture_anchor()?;
    let artifacts = fixture_artifacts();
    let reversed: Vec<ReplicatedWorldArtifact> = artifacts.iter().rev().cloned().collect();
    let local_inventory = vec![hex_digest("prolly-leaf-unchanged")];

    let mut head_a = MockHeadPort { anchor: anchor.clone() };
    let mut ev_a = MockEvidencePort { reject_digest: None };
    let mut dedupe_a = MockDedupePort::default();
    let receipt_a = replicate_world_mesh(&anchor, &artifacts, &local_inventory, &mut head_a, &mut ev_a, &mut dedupe_a)?;

    let mut head_b = MockHeadPort { anchor: anchor.clone() };
    let mut ev_b = MockEvidencePort { reject_digest: None };
    let mut dedupe_b = MockDedupePort::default();
    let receipt_b = replicate_world_mesh(&anchor, &reversed, &local_inventory, &mut head_b, &mut ev_b, &mut dedupe_b)?;

    assert_eq!(receipt_a.receipt_digest, receipt_b.receipt_digest);
    assert_eq!(receipt_a.canonical_record.bytes, receipt_b.canonical_record.bytes);
    assert_eq!(receipt_a.early_cutoff_skipped_digests, vec![hex_digest("prolly-leaf-unchanged")]);
    assert_eq!(receipt_a.replicated_digests.len(), 4);
    assert!(receipt_a.deduplicated_digests.is_empty());
    assert_eq!(receipt_a.verified_evidence_proof_digests, vec![hex_digest("derive-world-proof-42")]);
    assert_eq!(verify_world_mesh_receipt(&receipt_a), Ok(()));

    let retry_receipt =
        replicate_world_mesh(&anchor, &artifacts, &local_inventory, &mut head_a, &mut ev_a, &mut dedupe_a)?;
    assert!(retry_receipt.replicated_digests.is_empty());
    assert_eq!(retry_receipt.deduplicated_digests.len(), 4);
    assert_eq!(verify_world_mesh_receipt(&retry_receipt), Ok(()));

    let _dag = project_world_mesh_dag(&anchor, &artifacts, &local_inventory)?;
    Ok(())
}

#[test]
// r[verify aspen.w9.dag_sync_raft_mesh]
fn rejects_stale_raft_term_index_tampered_head_and_insufficient_quorum() -> Result<(), WorldMeshError> {
    let insufficient = LinearizableHeadAnchor::new_sealed(LinearizableHeadAnchorInput {
        world_id: "world-prod-1".into(),
        branch_id: "main".into(),
        raft_term: 7,
        raft_commit_index: 42,
        quorum_node_ids: vec!["node-a".into(), "node-b".into()],
        head_commit_digest: hex_digest("world-commit-42"),
        prolly_root_digest: hex_digest("prolly-root-42"),
        witness_ref: hex_digest("witness-42"),
    });
    assert_eq!(
        insufficient,
        Err(WorldMeshError::InsufficientQuorum {
            required: 3,
            observed: 2
        })
    );

    let observed = fixture_anchor()?;
    let stale_term = LinearizableHeadAnchor::new_sealed(LinearizableHeadAnchorInput {
        world_id: "world-prod-1".into(),
        branch_id: "main".into(),
        raft_term: 6,
        raft_commit_index: 42,
        quorum_node_ids: vec!["node-a".into(), "node-b".into(), "node-c".into()],
        head_commit_digest: hex_digest("world-commit-42"),
        prolly_root_digest: hex_digest("prolly-root-42"),
        witness_ref: hex_digest("witness-42"),
    })?;
    let artifacts = fixture_artifacts();
    let mut head = MockHeadPort {
        anchor: observed.clone(),
    };
    let mut ev = MockEvidencePort { reject_digest: None };
    let mut dedupe = MockDedupePort::default();

    assert_eq!(
        replicate_world_mesh(&stale_term, &artifacts, &[], &mut head, &mut ev, &mut dedupe),
        Err(WorldMeshError::StaleRaftTerm {
            claimed_term: 6,
            linearizable_term: 7
        })
    );

    let stale_index = LinearizableHeadAnchor::new_sealed(LinearizableHeadAnchorInput {
        world_id: "world-prod-1".into(),
        branch_id: "main".into(),
        raft_term: 7,
        raft_commit_index: 41,
        quorum_node_ids: vec!["node-a".into(), "node-b".into(), "node-c".into()],
        head_commit_digest: hex_digest("world-commit-42"),
        prolly_root_digest: hex_digest("prolly-root-42"),
        witness_ref: hex_digest("witness-42"),
    })?;
    assert_eq!(
        replicate_world_mesh(&stale_index, &artifacts, &[], &mut head, &mut ev, &mut dedupe),
        Err(WorldMeshError::StaleRaftCommitIndex {
            claimed_index: 41,
            linearizable_index: 42
        })
    );

    let mut tampered = observed;
    tampered.head_commit_digest = hex_digest("forged-commit");
    assert!(matches!(
        replicate_world_mesh(&tampered, &artifacts, &[], &mut head, &mut ev, &mut dedupe),
        Err(WorldMeshError::HeadClaimDigestMismatch { .. })
    ));
    Ok(())
}

fn assert_evidence_and_dedupe_denials(anchor: &LinearizableHeadAnchor, artifacts: &[ReplicatedWorldArtifact]) {
    let mut head = MockHeadPort { anchor: anchor.clone() };
    let mut dedupe = MockDedupePort::default();
    let mut ev_ok = MockEvidencePort { reject_digest: None };

    let without_proof: Vec<_> = artifacts
        .iter()
        .filter(|a| a.kind != WorldArtifactKind::DeriveWorldEvidenceProof)
        .cloned()
        .collect();
    assert_eq!(
        replicate_world_mesh(anchor, &without_proof, &[], &mut head, &mut ev_ok, &mut dedupe),
        Err(WorldMeshError::MissingEvidenceProof)
    );

    let mut ev_deny = MockEvidencePort {
        reject_digest: Some(hex_digest("derive-world-proof-42")),
    };
    assert_eq!(
        replicate_world_mesh(anchor, artifacts, &[], &mut head, &mut ev_deny, &mut dedupe),
        Err(WorldMeshError::EvidenceProofRejected {
            proof_digest: hex_digest("derive-world-proof-42"),
            reason: "signature invalid".to_string(),
        })
    );

    let mut dangling = artifacts.to_vec();
    dangling[1].parent_digests.push(hex_digest("missing-parent"));
    assert_eq!(
        replicate_world_mesh(anchor, &dangling, &[], &mut head, &mut ev_ok, &mut dedupe),
        Err(WorldMeshError::DanglingParentRef {
            artifact_digest: hex_digest("prolly-leaf-changed"),
            parent_digest: hex_digest("missing-parent"),
        })
    );

    let mut dedupe_conflict = MockDedupePort {
        seen: BTreeSet::new(),
        conflict_digest: Some(hex_digest("world-commit-42")),
    };
    assert_eq!(
        replicate_world_mesh(anchor, artifacts, &[], &mut head, &mut ev_ok, &mut dedupe_conflict),
        Err(WorldMeshError::DedupeConflict {
            artifact_digest: hex_digest("world-commit-42"),
            reason: "payload conflict on reused sequence".to_string(),
        })
    );
}

fn assert_bound_and_receipt_denials(
    anchor: &LinearizableHeadAnchor,
    artifacts: &[ReplicatedWorldArtifact],
) -> Result<(), WorldMeshError> {
    let mut too_many_parents = artifacts[0].clone();
    for idx in 0..=MAX_ARTIFACT_PARENTS {
        too_many_parents.parent_digests.push(hex_digest(&format!("parent-{idx}")));
    }
    assert_eq!(
        too_many_parents.validate(),
        Err(WorldMeshError::ParentCountExceeded {
            artifact_digest: too_many_parents.digest.clone(),
            count: MAX_ARTIFACT_PARENTS + 1,
            max: MAX_ARTIFACT_PARENTS,
        })
    );

    let oversized: Vec<_> = (0..=MAX_MESH_ARTIFACTS)
        .map(|idx| ReplicatedWorldArtifact {
            kind: WorldArtifactKind::ProllySubtree,
            digest: hex_digest(&format!("subtree-{idx}")),
            parent_digests: Vec::new(),
            schema_id: "aspen.prolly-subtree.v1".into(),
            encoded_bytes: 64,
        })
        .collect();
    assert_eq!(
        project_world_mesh_dag(anchor, &oversized, &[]),
        Err(WorldMeshError::ArtifactCountExceeded {
            count: MAX_MESH_ARTIFACTS + 1,
            max: MAX_MESH_ARTIFACTS,
        })
    );

    let mut head = MockHeadPort { anchor: anchor.clone() };
    let mut ev_ok = MockEvidencePort { reject_digest: None };
    let mut dedupe = MockDedupePort::default();
    let mut receipt = replicate_world_mesh(anchor, artifacts, &[], &mut head, &mut ev_ok, &mut dedupe)?;
    receipt.raft_term += 1;
    assert!(matches!(verify_world_mesh_receipt(&receipt), Err(WorldMeshError::ReceiptDigestMismatch { .. })));
    Ok(())
}

#[test]
// r[verify aspen.w9.dag_sync_raft_mesh]
fn rejects_missing_or_invalid_evidence_proof_dangling_parent_dedupe_conflict_and_bounds() -> Result<(), WorldMeshError>
{
    let anchor = fixture_anchor()?;
    let artifacts = fixture_artifacts();
    assert_evidence_and_dedupe_denials(&anchor, &artifacts);
    assert_bound_and_receipt_denials(&anchor, &artifacts)?;
    Ok(())
}
