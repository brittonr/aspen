use super::*;

fn ref_of(label: &str) -> String {
    molten_preserves_shell::content_ref_from_bytes(label.as_bytes())
}

#[test]
// r[verify aspen.w9.dag_sync_raft_mesh]
fn world_mesh_dedupe_suppresses_duplicates_and_rejects_conflicts_and_gaps()
-> std::result::Result<(), Box<dyn std::error::Error>> {
    let workspace = crate::test_support::process_workspace("w9-world-mesh-dedupe")?;
    let policy_refs = vec![ref_of("policy-v1")];
    let artifact_1 = ref_of("world-commit-1");
    let head_1 = ref_of("head-claim-1");
    let proof_1 = ref_of("evidence-proof-1");

    let req = WorldReplicationDedupRequest {
        store_root: workspace.as_ref(),
        world_id: "world-prod-1",
        branch_id: "main",
        producer_node: "node-leader",
        consumer_node: "node-follower-1",
        raft_term: 3,
        raft_commit_index: 1,
        artifact_ref: &artifact_1,
        head_claim_ref: &head_1,
        evidence_proof_ref: &proof_1,
        policy_refs: &policy_refs,
        gap_policy: crate::GapPolicy::Deny,
    };

    let first = deduplicate_world_mesh_delivery(&req)?;
    assert_eq!(first.decision_kind, crate::IdempotencyDecisionKind::First);
    assert!(first.should_apply_replication);

    let dup = deduplicate_world_mesh_delivery(&req)?;
    assert_eq!(dup.decision_kind, crate::IdempotencyDecisionKind::Duplicate);
    assert!(!dup.should_apply_replication);
    assert_eq!(dup.prior_receipt_ref.as_deref(), Some(first.receipt_ref.as_str()));

    let tampered_artifact = ref_of("world-commit-1-forged");
    let conflict_req = WorldReplicationDedupRequest {
        artifact_ref: &tampered_artifact,
        ..req.clone()
    };
    assert_eq!(
        deduplicate_world_mesh_delivery(&conflict_req),
        Err(WorldReplicationDedupError::ConflictDetected {
            sequence: 1,
            prior_receipt_ref: Some(first.receipt_ref.clone()),
        })
    );

    let gap_req = WorldReplicationDedupRequest {
        raft_commit_index: 3,
        ..req.clone()
    };
    assert_eq!(
        deduplicate_world_mesh_delivery(&gap_req),
        Err(WorldReplicationDedupError::SequenceGap {
            sequence: 3,
            decision: crate::IdempotencyDecisionKind::Gap,
        })
    );

    let bad_term = WorldReplicationDedupRequest { raft_term: 0, ..req };
    assert_eq!(
        deduplicate_world_mesh_delivery(&bad_term),
        Err(WorldReplicationDedupError::InvalidRaftCoordinates {
            raft_term: 0,
            raft_commit_index: 1,
        })
    );
    Ok(())
}
