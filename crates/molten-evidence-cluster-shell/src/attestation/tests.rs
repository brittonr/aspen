use super::*;

fn content_ref(label: &str) -> String {
    molten_preserves_shell::content_ref_from_bytes(label.as_bytes())
}

fn fixture_payload() -> WorldMeshProofPayload {
    WorldMeshProofPayload {
        world_id: "world-prod-1".into(),
        branch_id: "main".into(),
        raft_term: 5,
        raft_commit_index: 99,
        head_claim_ref: content_ref("head-claim-99"),
        world_commit_ref: content_ref("world-commit-99"),
        prolly_root_ref: content_ref("prolly-root-99"),
        replicated_artifact_refs: vec![content_ref("subtree-b"), content_ref("subtree-a")],
    }
}

#[test]
// r[verify aspen.w9.dag_sync_raft_mesh]
fn seals_and_verifies_world_mesh_proof_deterministically_and_fails_closed_on_tampering()
-> Result<(), WorldMeshProofError> {
    let payload = fixture_payload();
    let mut reordered = payload.clone();
    reordered.replicated_artifact_refs.reverse();

    let sealed_a = seal_world_mesh_proof(&payload, "aspen-fleet-signer", "fleet-root-1", "secret-key-1", &[])?;
    let sealed_b = seal_world_mesh_proof(&reordered, "aspen-fleet-signer", "fleet-root-1", "secret-key-1", &[])?;
    assert_eq!(sealed_a.subject_ref, sealed_b.subject_ref);

    let verified = verify_world_mesh_proof(
        &sealed_a.signed_envelope,
        &payload,
        "aspen-fleet-signer",
        "fleet-root-1",
        "secret-key-1",
    )?;
    assert_eq!(verified.subject_ref, sealed_a.subject_ref);

    // Wrong key fails closed.
    assert!(matches!(
        verify_world_mesh_proof(&sealed_a.signed_envelope, &payload, "aspen-fleet-signer", "fleet-root-1", "wrong-key",),
        Err(WorldMeshProofError::VerificationFailed { .. })
    ));

    // Tampered expected payload (different prolly root) fails closed.
    let mut tampered_payload = payload.clone();
    tampered_payload.prolly_root_ref = content_ref("prolly-root-forged");
    assert!(matches!(
        verify_world_mesh_proof(
            &sealed_a.signed_envelope,
            &tampered_payload,
            "aspen-fleet-signer",
            "fleet-root-1",
            "secret-key-1",
        ),
        Err(WorldMeshProofError::VerificationFailed { .. })
    ));

    // Empty artifact refs fails closed.
    let mut empty = payload.clone();
    empty.replicated_artifact_refs.clear();
    assert_eq!(
        seal_world_mesh_proof(&empty, "aspen-fleet-signer", "fleet-root-1", "secret-key-1", &[]),
        Err(WorldMeshProofError::EmptyArtifactRefs)
    );

    // Oversized artifact refs fails closed.
    let mut oversized = payload;
    oversized.replicated_artifact_refs =
        (0..=MAX_PROOF_ARTIFACT_REFS).map(|idx| content_ref(&format!("artifact-{idx}"))).collect();
    assert_eq!(
        seal_world_mesh_proof(&oversized, "aspen-fleet-signer", "fleet-root-1", "secret-key-1", &[]),
        Err(WorldMeshProofError::ArtifactRefLimitExceeded {
            count: MAX_PROOF_ARTIFACT_REFS + 1,
            max: MAX_PROOF_ARTIFACT_REFS,
        })
    );
    Ok(())
}
