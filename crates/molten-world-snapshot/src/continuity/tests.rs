use molten_core::world_commit::CaptureRequest;
use molten_core::world_commit::ClosureRequest;
use molten_core::world_commit::ObservationStability;
use molten_core::world_commit::RevisionFence;
use molten_core::world_commit::RevisionRecheck;
use molten_core::world_commit::RootClosureObservation;
use molten_core::world_commit::RootKind;
use molten_core::world_commit::RootObservation;
use molten_core::world_commit::SnapshotProfile;
use molten_core::world_commit::SnapshotProfileKind;
use molten_core::world_commit::SnapshotProfileRef;
use molten_core::world_commit::WorldCommitBounds;
use molten_core::world_commit::WorldCommitVersion;
use molten_core::world_commit::WorldRootRef;

use super::*;

fn b3(ch: char) -> String {
    format!("blake3:{}", std::iter::repeat_n(ch, 64).collect::<String>())
}

fn b3_id(id: u64) -> String {
    format!("blake3:{id:064x}")
}

struct TestRestoreAuthorityVerifier {
    allowed_grant_ref: String,
}

impl RestoreAuthorityVerifierPort for TestRestoreAuthorityVerifier {
    fn is_authority_verifier_wired(&self) -> bool {
        true
    }

    fn verify_restore_authority(
        &self,
        claim: &ContinuityRestoreAuthorityClaim,
        _now_tick: u64,
    ) -> Result<(), RestoreAdmissionError> {
        if claim.authority_grant_ref == self.allowed_grant_ref {
            Ok(())
        } else {
            Err(RestoreAdmissionError::AuthorityVerifierDenied("untrusted authority grant".to_string()))
        }
    }
}

struct TestRestoreSchemaVerifier;

impl RestoreSchemaVerifierPort for TestRestoreSchemaVerifier {
    fn is_schema_verifier_wired(&self) -> bool {
        true
    }

    fn verify_restore_schema(&self, claim: &ContinuityRestoreSchemaClaim) -> Result<(), RestoreAdmissionError> {
        if claim.schema_id == "molten-world-commit-v1" {
            Ok(())
        } else {
            Err(RestoreAdmissionError::SchemaVerifierDenied("unsupported schema".to_string()))
        }
    }
}

fn mint_restore_witnesses(
    commit: &CanonicalContinuityCommit,
    granted_at_tick: u64,
    expires_at_tick: u64,
    now_tick: u64,
) -> (VerifiedRestoreAuthorityWitness, VerifiedRestoreSchemaWitness) {
    let auth_verifier = TestRestoreAuthorityVerifier {
        allowed_grant_ref: b3('f'),
    };
    let auth = admit_continuity_restore_authority(
        &ContinuityRestoreAuthorityClaim {
            commit_ref: commit.commit_ref.as_str().to_string(),
            namespace_id: "continuity.personal.alice".to_string(),
            requester_ref: b3('1'),
            authority_grant_ref: b3('f'),
            granted_at_tick,
            expires_at_tick,
        },
        &auth_verifier,
        now_tick,
    )
    .expect("mint restore authority witness");
    let schema = admit_continuity_restore_schema(
        &ContinuityRestoreSchemaClaim {
            commit_ref: commit.commit_ref.as_str().to_string(),
            profile_ref: commit.core.profile.profile_ref.as_str().to_string(),
            schema_id: "molten-world-commit-v1".to_string(),
            schema_digest_ref: b3('2'),
        },
        &TestRestoreSchemaVerifier,
    )
    .expect("mint restore schema witness");
    (auth, schema)
}

fn logical_observations(prolly_root_ref: &str, durable_rev: u64) -> Vec<RootObservation> {
    SnapshotProfileKind::Logical
        .required_roots()
        .iter()
        .copied()
        .enumerate()
        .map(|(idx, kind)| {
            let ref_str = if kind == RootKind::DurableState {
                prolly_root_ref.to_string()
            } else {
                b3_id((idx as u64).saturating_add(1))
            };
            let stability = if kind == RootKind::DurableState {
                ObservationStability::Mutable(
                    RevisionFence::new(RootKind::DurableState, "prolly-continuity-head", durable_rev).expect("fence"),
                )
            } else {
                ObservationStability::Immutable
            };
            RootObservation {
                root: WorldRootRef::parse(kind, ref_str).expect("valid world root"),
                source_kind: kind,
                schema_validated: true,
                stability,
                durable: true,
                inventory_complete: true,
            }
        })
        .collect()
}

fn valid_capture_request(kind: ContinuitySnapshotKind, recheck_rev: u64) -> ContinuitySnapshotCaptureRequest {
    let prolly_root = b3('a');
    let observations = logical_observations(&prolly_root, 7);
    ContinuitySnapshotCaptureRequest {
        kind,
        namespace_id: "continuity.personal.alice".to_string(),
        prolly_root_ref: prolly_root,
        prolly_nodes: vec![ProllyNodeObservation {
            node_ref: b3('b'),
            is_present: true,
            is_identity_verified: true,
        }],
        mantle_blobs: vec![MantleCasBlobObservation {
            blob_ref: b3('c'),
            bao_outboard_ref: Some(b3('d')),
            byte_len: 8_192,
            is_present: true,
            is_blake3_verified: true,
            is_bao_verified: true,
        }],
        retention_cohort_ref: b3('e'),
        capture_request: CaptureRequest {
            version: WorldCommitVersion::V1,
            profile: SnapshotProfile {
                kind: SnapshotProfileKind::Logical,
                profile_ref: SnapshotProfileRef::new(b3_id(99)).expect("profile ref"),
                cohort_ref: None,
            },
            parents: Vec::new(),
            observations,
            bounds: WorldCommitBounds::default(),
        },
        rechecks: vec![RevisionRecheck {
            root_kind: RootKind::DurableState,
            source_id: "prolly-continuity-head".to_string(),
            current_revision: recheck_rev,
            inventory_complete: true,
        }],
    }
}

// r[verify molten.world_commit.continuity_snapshot_retention]
#[test]
fn complete_workspace_and_drop_snapshots_publish_world_commit_and_plan_pure_restore() {
    for kind in [
        ContinuitySnapshotKind::WorkspaceCheckpoint,
        ContinuitySnapshotKind::MeshDropTransferRoot,
    ] {
        let req = valid_capture_request(kind, 7);
        let commit = capture_continuity_world_commit(&req).expect("complete continuity snapshot captures");
        assert!(commit.commit_ref.as_str().starts_with("blake3:"));
        assert!(commit.receipt_ref.starts_with("blake3:"));
        assert_eq!(commit.mantle_blob_refs, vec![b3('c')]);

        let closure_request = ClosureRequest {
            commit_ref: commit.commit_ref.clone(),
            core: commit.core.clone(),
            roots: commit
                .core
                .roots
                .iter()
                .cloned()
                .map(|root| RootClosureObservation {
                    root,
                    object_present: true,
                    identity_matches: true,
                    schema_matches: true,
                })
                .collect(),
            parent_graph: Vec::new(),
            bounds: WorldCommitBounds::default(),
        };
        let (auth_witness, schema_witness) = mint_restore_witnesses(&commit, 100, 500, 150);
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

// r[verify molten.world_commit.continuity_snapshot_retention]
#[test]
fn missing_mantle_closure_ambient_paths_drifted_fence_and_revoked_authority_fail_closed() {
    // 1. Missing Mantle CAS blob fails closed.
    let mut missing_blob = valid_capture_request(ContinuitySnapshotKind::MeshDropTransferRoot, 7);
    missing_blob.mantle_blobs[0].is_present = false;
    let err = capture_continuity_world_commit(&missing_blob).expect_err("missing blob must deny");
    assert_eq!(err.kind, ContinuitySnapshotDenialKind::MissingMantleCasClosure);
    assert!(err.receipt_ref.starts_with("blake3:"));

    // 2. Failed Bao verification fails closed.
    let mut bad_bao = valid_capture_request(ContinuitySnapshotKind::MeshDropTransferRoot, 7);
    bad_bao.mantle_blobs[0].is_bao_verified = false;
    let err = capture_continuity_world_commit(&bad_bao).expect_err("failed bao must deny");
    assert_eq!(err.kind, ContinuitySnapshotDenialKind::MissingMantleCasClosure);

    // 3. Ambient filesystem path instead of lowercase blake3 ref fails closed.
    let mut raw_path = valid_capture_request(ContinuitySnapshotKind::WorkspaceCheckpoint, 7);
    raw_path.mantle_blobs[0].blob_ref = "/var/lib/aspen/blob.dat".to_string();
    let err = capture_continuity_world_commit(&raw_path).expect_err("raw path must deny");
    assert_eq!(err.kind, ContinuitySnapshotDenialKind::InvalidContentRef);

    // 4. Drifted mutable revision fence fails closed without publishing.
    let drifted = valid_capture_request(ContinuitySnapshotKind::WorkspaceCheckpoint, 8);
    let err = capture_continuity_world_commit(&drifted).expect_err("drifted fence must deny");
    assert_eq!(err.kind, ContinuitySnapshotDenialKind::RevisionFenceDrifted);

    // 5. Pure restore planning denies when current authority is revoked.
    let valid_req = valid_capture_request(ContinuitySnapshotKind::WorkspaceCheckpoint, 7);
    let commit = capture_continuity_world_commit(&valid_req).expect("capture valid");
    let closure_request = ClosureRequest {
        commit_ref: commit.commit_ref.clone(),
        core: commit.core.clone(),
        roots: commit
            .core
            .roots
            .iter()
            .cloned()
            .map(|root| RootClosureObservation {
                root,
                object_present: true,
                identity_matches: true,
                schema_matches: true,
            })
            .collect(),
        parent_graph: Vec::new(),
        bounds: WorldCommitBounds::default(),
    };
    let (auth_witness, schema_witness) = mint_restore_witnesses(&commit, 100, 500, 150);

    // 5a. Unwired authority and schema verifiers MUST deny fail-closed.
    assert_eq!(
        admit_continuity_restore_authority(
            &ContinuityRestoreAuthorityClaim {
                commit_ref: commit.commit_ref.as_str().to_string(),
                namespace_id: "continuity.personal.alice".to_string(),
                requester_ref: b3('1'),
                authority_grant_ref: b3('f'),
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
                schema_digest_ref: b3('2'),
            },
            &UnwiredRestoreSchemaVerifier,
        ),
        Err(RestoreAdmissionError::UnwiredSchemaVerifier)
    );

    // 5b. Missing authority witness (`None`) denies fail-closed.
    let denied = plan_continuity_snapshot_restore(ContinuityRestoreRequest {
        commit: &commit,
        closure_request: &closure_request,
        mantle_blobs: &valid_req.mantle_blobs,
        authority_witness: None,
        schema_witness: Some(&schema_witness),
        now_tick: 150,
    })
    .expect_err("missing authority witness must deny restore plan");
    assert_eq!(denied.kind, ContinuitySnapshotDenialKind::AuthorityOrSchemaDenied);

    // 5c. Missing schema witness (`None`) denies fail-closed.
    let denied_schema = plan_continuity_snapshot_restore(ContinuityRestoreRequest {
        commit: &commit,
        closure_request: &closure_request,
        mantle_blobs: &valid_req.mantle_blobs,
        authority_witness: Some(&auth_witness),
        schema_witness: None,
        now_tick: 150,
    })
    .expect_err("missing schema witness must deny restore plan");
    assert_eq!(denied_schema.kind, ContinuitySnapshotDenialKind::AuthorityOrSchemaDenied);

    // 5d. Expired authority witness denies fail-closed.
    let denied_expired = plan_continuity_snapshot_restore(ContinuityRestoreRequest {
        commit: &commit,
        closure_request: &closure_request,
        mantle_blobs: &valid_req.mantle_blobs,
        authority_witness: Some(&auth_witness),
        schema_witness: Some(&schema_witness),
        now_tick: 500,
    })
    .expect_err("expired authority witness must deny restore plan");
    assert_eq!(denied_expired.kind, ContinuitySnapshotDenialKind::AuthorityOrSchemaDenied);

    // 5e. Witness minted for a different commit_ref denies fail-closed (cross-commit replay).
    let wrong_commit_auth = admit_continuity_restore_authority(
        &ContinuityRestoreAuthorityClaim {
            commit_ref: b3('9'),
            namespace_id: "continuity.personal.alice".to_string(),
            requester_ref: b3('1'),
            authority_grant_ref: b3('f'),
            granted_at_tick: 100,
            expires_at_tick: 500,
        },
        &TestRestoreAuthorityVerifier {
            allowed_grant_ref: b3('f'),
        },
        150,
    )
    .expect("mint witness for other commit");
    let denied_mismatch = plan_continuity_snapshot_restore(ContinuityRestoreRequest {
        commit: &commit,
        closure_request: &closure_request,
        mantle_blobs: &valid_req.mantle_blobs,
        authority_witness: Some(&wrong_commit_auth),
        schema_witness: Some(&schema_witness),
        now_tick: 150,
    })
    .expect_err("wrong commit_ref witness must deny restore plan");
    assert_eq!(denied_mismatch.kind, ContinuitySnapshotDenialKind::AuthorityOrSchemaDenied);
}
