mod helpers;

use super::*;

// r[verify molten.world_commit.continuity_snapshot_retention]
#[test]
fn complete_workspace_and_drop_snapshots_publish_world_commit_and_plan_pure_restore() {
    for kind in [
        ContinuitySnapshotKind::WorkspaceCheckpoint,
        ContinuitySnapshotKind::MeshDropTransferRoot,
    ] {
        let req = helpers::valid_capture_request(kind, 7);
        let commit = capture_continuity_world_commit(&req).expect("complete continuity snapshot captures");
        assert!(commit.commit_ref.as_str().starts_with("blake3:"));
        assert!(commit.receipt_ref.starts_with("blake3:"));
        assert_eq!(commit.mantle_blob_refs, vec![helpers::b3('c')]);

        let closure_request = helpers::build_closure_request(&commit);
        let (auth_witness, schema_witness) = helpers::mint_restore_witnesses(&commit, 100, 500, 150);
        let restore_plan = plan_continuity_snapshot_restore(ContinuityRestoreRequest {
            commit: &commit,
            closure_request: &closure_request,
            mantle_blobs: &req.mantle_blobs,
            authority_witness: Some(&auth_witness),
            schema_witness: Some(&schema_witness),
            now_tick: 150,
        })
        .expect("pure restore plan succeeds");
        assert!(restore_plan.plan_ref.starts_with("blake3:"));
        assert!(restore_plan.world_commit_plan.current_admission_required);
    }
}

fn assert_capture_denials() {
    let mut missing_blob = helpers::valid_capture_request(ContinuitySnapshotKind::MeshDropTransferRoot, 7);
    missing_blob.mantle_blobs[0].is_present = false;
    let err = capture_continuity_world_commit(&missing_blob).expect_err("missing blob must deny");
    assert_eq!(err.kind, ContinuitySnapshotDenialKind::MissingMantleCasClosure);
    assert!(err.receipt_ref.starts_with("blake3:"));

    let mut bad_bao = helpers::valid_capture_request(ContinuitySnapshotKind::MeshDropTransferRoot, 7);
    bad_bao.mantle_blobs[0].is_bao_verified = false;
    let err = capture_continuity_world_commit(&bad_bao).expect_err("failed bao must deny");
    assert_eq!(err.kind, ContinuitySnapshotDenialKind::MissingMantleCasClosure);

    let mut raw_path = helpers::valid_capture_request(ContinuitySnapshotKind::WorkspaceCheckpoint, 7);
    raw_path.mantle_blobs[0].blob_ref = "/var/lib/aspen/blob.dat".to_string();
    let err = capture_continuity_world_commit(&raw_path).expect_err("raw path must deny");
    assert_eq!(err.kind, ContinuitySnapshotDenialKind::InvalidContentRef);

    let drifted = helpers::valid_capture_request(ContinuitySnapshotKind::WorkspaceCheckpoint, 8);
    let err = capture_continuity_world_commit(&drifted).expect_err("drifted fence must deny");
    assert_eq!(err.kind, ContinuitySnapshotDenialKind::RevisionFenceDrifted);
}

fn assert_unwired_verifiers_deny(commit: &CanonicalContinuityCommit) {
    assert_eq!(
        admit_continuity_restore_authority(
            &ContinuityRestoreAuthorityClaim {
                commit_ref: commit.commit_ref.as_str().to_string(),
                namespace_id: "continuity.personal.alice".to_string(),
                requester_ref: helpers::b3('1'),
                authority_grant_ref: helpers::b3('f'),
                granted_at_tick: 100,
                expires_at_tick: 500,
            },
            &UnwiredRestoreAuthorityVerifier,
            150,
        ),
        Err(RestoreAdmissionError::UnwiredAuthorityVerifier)
    );
    assert_eq!(
        admit_continuity_restore_schema(
            &ContinuityRestoreSchemaClaim {
                commit_ref: commit.commit_ref.as_str().to_string(),
                profile_ref: commit.core.profile.profile_ref.as_str().to_string(),
                schema_id: "molten-world-commit-v1".to_string(),
                schema_digest_ref: helpers::b3('2'),
            },
            &UnwiredRestoreSchemaVerifier,
        ),
        Err(RestoreAdmissionError::UnwiredSchemaVerifier)
    );
}

fn assert_restore_authority_denials(
    commit: &CanonicalContinuityCommit,
    closure_request: &molten_core::world_commit::ClosureRequest,
    mantle_blobs: &[MantleCasBlobObservation],
) {
    let (auth_witness, schema_witness) = helpers::mint_restore_witnesses(commit, 100, 500, 150);

    let denied = plan_continuity_snapshot_restore(ContinuityRestoreRequest {
        commit,
        closure_request,
        mantle_blobs,
        authority_witness: None,
        schema_witness: Some(&schema_witness),
        now_tick: 150,
    })
    .expect_err("missing authority witness must deny restore plan");
    assert_eq!(denied.kind, ContinuitySnapshotDenialKind::AuthorityOrSchemaDenied);

    let denied_schema = plan_continuity_snapshot_restore(ContinuityRestoreRequest {
        commit,
        closure_request,
        mantle_blobs,
        authority_witness: Some(&auth_witness),
        schema_witness: None,
        now_tick: 150,
    })
    .expect_err("missing schema witness must deny restore plan");
    assert_eq!(denied_schema.kind, ContinuitySnapshotDenialKind::AuthorityOrSchemaDenied);

    let denied_expired = plan_continuity_snapshot_restore(ContinuityRestoreRequest {
        commit,
        closure_request,
        mantle_blobs,
        authority_witness: Some(&auth_witness),
        schema_witness: Some(&schema_witness),
        now_tick: 500,
    })
    .expect_err("expired authority witness must deny restore plan");
    assert_eq!(denied_expired.kind, ContinuitySnapshotDenialKind::AuthorityOrSchemaDenied);

    let wrong_commit_auth = admit_continuity_restore_authority(
        &ContinuityRestoreAuthorityClaim {
            commit_ref: helpers::b3('9'),
            namespace_id: "continuity.personal.alice".to_string(),
            requester_ref: helpers::b3('1'),
            authority_grant_ref: helpers::b3('f'),
            granted_at_tick: 100,
            expires_at_tick: 500,
        },
        &helpers::TestRestoreAuthorityVerifier {
            allowed_grant_ref: helpers::b3('f'),
        },
        150,
    )
    .expect("mint witness for other commit");
    let denied_mismatch = plan_continuity_snapshot_restore(ContinuityRestoreRequest {
        commit,
        closure_request,
        mantle_blobs,
        authority_witness: Some(&wrong_commit_auth),
        schema_witness: Some(&schema_witness),
        now_tick: 150,
    })
    .expect_err("wrong commit_ref witness must deny restore plan");
    assert_eq!(denied_mismatch.kind, ContinuitySnapshotDenialKind::AuthorityOrSchemaDenied);
}

// r[verify molten.world_commit.continuity_snapshot_retention]
#[test]
fn missing_mantle_closure_ambient_paths_drifted_fence_and_revoked_authority_fail_closed() {
    assert_capture_denials();
    let valid_req = helpers::valid_capture_request(ContinuitySnapshotKind::WorkspaceCheckpoint, 7);
    let commit = capture_continuity_world_commit(&valid_req).expect("capture valid");
    let closure_request = helpers::build_closure_request(&commit);
    assert_unwired_verifiers_deny(&commit);
    assert_restore_authority_denials(&commit, &closure_request, &valid_req.mantle_blobs);
}
