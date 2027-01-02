//! Positive and negative conformance tests for `r[aspen.w9.dag_sync_raft_mesh]`.

mod helpers;

fn run_bundle_transfer(
    claimed_anchor: &super::LinearizableHeadAnchor,
    artifacts: &[super::ReplicatedArtifact],
    local_inventory_digests: &[String],
    ports: super::TransferPorts<'_, helpers::MockHeadPort, helpers::MockEvidencePort, helpers::MockDedupePort>,
) -> Result<super::ReplicationReceipt, super::ReplicationFailure> {
    super::execute_bundle_transfer(
        super::TransferBatchInput {
            claimed_anchor,
            artifacts,
            local_inventory_digests,
        },
        ports,
    )
}

#[test]
// r[verify aspen.w9.dag_sync_raft_mesh]
fn replicates_deterministically_with_early_cutoff_dedupe_and_verified_receipt() -> Result<(), super::ReplicationFailure>
{
    let anchor = helpers::fixture_anchor()?;
    let artifacts = helpers::fixture_artifacts();
    let reversed: Vec<super::ReplicatedArtifact> = artifacts.iter().rev().cloned().collect();
    let local_inventory = vec![helpers::hex_digest("prolly-leaf-unchanged")];

    let mut head_a = helpers::MockHeadPort { anchor: anchor.clone() };
    let mut ev_a = helpers::MockEvidencePort { reject_digest: None };
    let mut dedupe_a = helpers::MockDedupePort::default();
    let receipt_a = run_bundle_transfer(&anchor, &artifacts, &local_inventory, super::TransferPorts {
        head: &mut head_a,
        evidence: &mut ev_a,
        dedupe: &mut dedupe_a,
    })?;

    let mut head_b = helpers::MockHeadPort { anchor: anchor.clone() };
    let mut ev_b = helpers::MockEvidencePort { reject_digest: None };
    let mut dedupe_b = helpers::MockDedupePort::default();
    let receipt_b = run_bundle_transfer(&anchor, &reversed, &local_inventory, super::TransferPorts {
        head: &mut head_b,
        evidence: &mut ev_b,
        dedupe: &mut dedupe_b,
    })?;

    assert_eq!(receipt_a.receipt_digest, receipt_b.receipt_digest);
    assert_eq!(receipt_a.canonical_record.bytes, receipt_b.canonical_record.bytes);
    assert_eq!(receipt_a.early_cutoff_skipped_digests, vec![helpers::hex_digest("prolly-leaf-unchanged")]);
    assert_eq!(receipt_a.replicated_digests.len(), 4);
    assert!(receipt_a.deduplicated_digests.is_empty());
    assert_eq!(receipt_a.verified_evidence_proof_digests, vec![helpers::hex_digest("derive-world-proof-42")]);
    assert_eq!(super::verify_bundle_receipt(&receipt_a), Ok(()));

    let retry_receipt = run_bundle_transfer(&anchor, &artifacts, &local_inventory, super::TransferPorts {
        head: &mut head_a,
        evidence: &mut ev_a,
        dedupe: &mut dedupe_a,
    })?;
    assert!(retry_receipt.replicated_digests.is_empty());
    assert_eq!(retry_receipt.deduplicated_digests.len(), 4);
    assert_eq!(super::verify_bundle_receipt(&retry_receipt), Ok(()));

    let _dag = super::project_bundle_graph(&anchor, &artifacts, &local_inventory)?;
    Ok(())
}

struct RaftCoords {
    term: u64,
    commit_index: u64,
}

fn sealed_anchor(
    coords: RaftCoords,
    quorum: &[&str],
) -> Result<super::LinearizableHeadAnchor, super::ReplicationFailure> {
    super::LinearizableHeadAnchor::new_sealed(super::LinearizableHeadAnchorInput {
        world_id: "world-prod-1".into(),
        branch_id: "main".into(),
        raft_term: coords.term,
        raft_commit_index: coords.commit_index,
        quorum_node_ids: quorum.iter().map(|node| (*node).into()).collect(),
        head_commit_digest: helpers::hex_digest("world-commit-42"),
        prolly_root_digest: helpers::hex_digest("prolly-root-42"),
        witness_ref: helpers::hex_digest("witness-42"),
    })
}

#[test]
// r[verify aspen.w9.dag_sync_raft_mesh]
fn rejects_stale_raft_term_index_tampered_head_and_insufficient_quorum() -> Result<(), super::ReplicationFailure> {
    assert_eq!(
        sealed_anchor(
            RaftCoords {
                term: 7,
                commit_index: 42
            },
            &["node-a", "node-b"]
        ),
        Err(super::ReplicationFailure::InsufficientQuorum {
            required: 3,
            observed: 2
        })
    );

    let observed = helpers::fixture_anchor()?;
    let stale_term = sealed_anchor(
        RaftCoords {
            term: 6,
            commit_index: 42,
        },
        &["node-a", "node-b", "node-c"],
    )?;
    let artifacts = helpers::fixture_artifacts();
    let mut head = helpers::MockHeadPort {
        anchor: observed.clone(),
    };
    let mut ev = helpers::MockEvidencePort { reject_digest: None };
    let mut dedupe = helpers::MockDedupePort::default();

    assert_eq!(
        run_bundle_transfer(&stale_term, &artifacts, &[], super::TransferPorts {
            head: &mut head,
            evidence: &mut ev,
            dedupe: &mut dedupe,
        }),
        Err(super::ReplicationFailure::StaleRaftTerm {
            claimed_term: 6,
            linearizable_term: 7
        })
    );

    let stale_index = sealed_anchor(
        RaftCoords {
            term: 7,
            commit_index: 41,
        },
        &["node-a", "node-b", "node-c"],
    )?;
    assert_eq!(
        run_bundle_transfer(&stale_index, &artifacts, &[], super::TransferPorts {
            head: &mut head,
            evidence: &mut ev,
            dedupe: &mut dedupe,
        }),
        Err(super::ReplicationFailure::StaleRaftCommitIndex {
            claimed_index: 41,
            linearizable_index: 42
        })
    );

    let mut tampered = observed;
    tampered.head_commit_digest = helpers::hex_digest("forged-commit");
    assert!(matches!(
        run_bundle_transfer(&tampered, &artifacts, &[], super::TransferPorts {
            head: &mut head,
            evidence: &mut ev,
            dedupe: &mut dedupe,
        }),
        Err(super::ReplicationFailure::HeadClaimDigestMismatch { .. })
    ));
    Ok(())
}

fn assert_evidence_and_dedupe_denials(anchor: &super::LinearizableHeadAnchor, artifacts: &[super::ReplicatedArtifact]) {
    let mut head = helpers::MockHeadPort { anchor: anchor.clone() };
    let mut dedupe = helpers::MockDedupePort::default();
    let mut ev_ok = helpers::MockEvidencePort { reject_digest: None };

    let without_proof: Vec<_> = artifacts
        .iter()
        .filter(|a| a.kind != super::ReplicatedArtifactKind::DeriveWorldEvidenceProof)
        .cloned()
        .collect();
    assert_eq!(
        run_bundle_transfer(anchor, &without_proof, &[], super::TransferPorts {
            head: &mut head,
            evidence: &mut ev_ok,
            dedupe: &mut dedupe,
        }),
        Err(super::ReplicationFailure::MissingEvidenceProof)
    );

    let mut ev_deny = helpers::MockEvidencePort {
        reject_digest: Some(helpers::hex_digest("derive-world-proof-42")),
    };
    assert_eq!(
        run_bundle_transfer(anchor, artifacts, &[], super::TransferPorts {
            head: &mut head,
            evidence: &mut ev_deny,
            dedupe: &mut dedupe,
        }),
        Err(super::ReplicationFailure::EvidenceProofRejected {
            proof_digest: helpers::hex_digest("derive-world-proof-42"),
            reason: "signature invalid".to_string(),
        })
    );

    let mut dangling = artifacts.to_vec();
    dangling[1].parent_digests.push(helpers::hex_digest("missing-parent"));
    assert_eq!(
        run_bundle_transfer(anchor, &dangling, &[], super::TransferPorts {
            head: &mut head,
            evidence: &mut ev_ok,
            dedupe: &mut dedupe,
        }),
        Err(super::ReplicationFailure::DanglingParentRef {
            artifact_digest: helpers::hex_digest("prolly-leaf-changed"),
            parent_digest: helpers::hex_digest("missing-parent"),
        })
    );

    let mut dedupe_conflict = helpers::MockDedupePort {
        seen: std::collections::BTreeSet::new(),
        conflict_digest: Some(helpers::hex_digest("world-commit-42")),
    };
    assert_eq!(
        run_bundle_transfer(anchor, artifacts, &[], super::TransferPorts {
            head: &mut head,
            evidence: &mut ev_ok,
            dedupe: &mut dedupe_conflict,
        }),
        Err(super::ReplicationFailure::DedupeConflict {
            artifact_digest: helpers::hex_digest("world-commit-42"),
            reason: "payload conflict on reused sequence".to_string(),
        })
    );
}

fn assert_bound_and_receipt_denials(
    anchor: &super::LinearizableHeadAnchor,
    artifacts: &[super::ReplicatedArtifact],
) -> Result<(), super::ReplicationFailure> {
    let mut too_many_parents = artifacts[0].clone();
    for idx in 0..=super::MAX_ARTIFACT_PARENTS {
        too_many_parents.parent_digests.push(helpers::hex_digest(&format!("parent-{idx}")));
    }
    assert_eq!(
        too_many_parents.validate(),
        Err(super::ReplicationFailure::ParentCountExceeded {
            artifact_digest: too_many_parents.digest.clone(),
            count: super::MAX_ARTIFACT_PARENTS + 1,
            max: super::MAX_ARTIFACT_PARENTS,
        })
    );

    let oversized: Vec<_> = (0..=super::MAX_MESH_ARTIFACTS)
        .map(|idx| super::ReplicatedArtifact {
            kind: super::ReplicatedArtifactKind::ProllySubtree,
            digest: helpers::hex_digest(&format!("subtree-{idx}")),
            parent_digests: Vec::new(),
            schema_id: "aspen.prolly-subtree.v1".into(),
            encoded_bytes: 64,
        })
        .collect();
    assert_eq!(
        super::project_bundle_graph(anchor, &oversized, &[]),
        Err(super::ReplicationFailure::ArtifactCountExceeded {
            count: super::MAX_MESH_ARTIFACTS + 1,
            max: super::MAX_MESH_ARTIFACTS,
        })
    );

    let mut head = helpers::MockHeadPort { anchor: anchor.clone() };
    let mut ev_ok = helpers::MockEvidencePort { reject_digest: None };
    let mut dedupe = helpers::MockDedupePort::default();
    let mut receipt = run_bundle_transfer(anchor, artifacts, &[], super::TransferPorts {
        head: &mut head,
        evidence: &mut ev_ok,
        dedupe: &mut dedupe,
    })?;
    receipt.raft_term += 1;
    assert!(matches!(
        super::verify_bundle_receipt(&receipt),
        Err(super::ReplicationFailure::ReceiptDigestMismatch { .. })
    ));
    Ok(())
}

#[test]
// r[verify aspen.w9.dag_sync_raft_mesh]
fn rejects_missing_or_invalid_evidence_proof_dangling_parent_dedupe_conflict_and_bounds()
-> Result<(), super::ReplicationFailure> {
    let anchor = helpers::fixture_anchor()?;
    let artifacts = helpers::fixture_artifacts();
    assert_evidence_and_dedupe_denials(&anchor, &artifacts);
    assert_bound_and_receipt_denials(&anchor, &artifacts)?;
    Ok(())
}
