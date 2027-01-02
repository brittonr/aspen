use super::super::*;

pub fn b3(ch: char) -> String {
    format!("blake3:{}", std::iter::repeat_n(ch, 64).collect::<String>())
}

pub fn b3_id(id: u64) -> String {
    format!("blake3:{id:064x}")
}

pub struct TestRestoreAuthorityVerifier {
    pub allowed_grant_ref: String,
}

impl RestoreAuthorityVerifierPort for TestRestoreAuthorityVerifier {
    fn is_authority_verifier_wired(&self) -> bool {
        true
    }

    fn verify_restore_authority(&self, claim: &RestoreGrantClaim, _now_tick: u64) -> Result<(), RestoreAdmissionError> {
        if claim.authority_grant_ref == self.allowed_grant_ref {
            Ok(())
        } else {
            Err(RestoreAdmissionError::AuthorityVerifierDenied("untrusted authority grant".to_string()))
        }
    }
}

pub struct TestRestoreSchemaVerifier;

impl RestoreSchemaVerifierPort for TestRestoreSchemaVerifier {
    fn is_schema_verifier_wired(&self) -> bool {
        true
    }

    fn verify_restore_schema(&self, claim: &RestoreSchemaClaim) -> Result<(), RestoreAdmissionError> {
        if claim.schema_id == "molten-world-commit-v1" {
            Ok(())
        } else {
            Err(RestoreAdmissionError::SchemaVerifierDenied("unsupported schema".to_string()))
        }
    }
}

pub struct RestoreWitnessTicks {
    pub granted_at_tick: u64,
    pub expires_at_tick: u64,
    pub now_tick: u64,
}

pub fn mint_restore_witnesses(
    commit: &CanonicalCheckpointCommit,
    ticks: RestoreWitnessTicks,
) -> (VerifiedRestoreGrantProof, VerifiedRestoreSchemaProof) {
    let auth_verifier = TestRestoreAuthorityVerifier {
        allowed_grant_ref: b3('f'),
    };
    let auth = admit_restore_grant(
        &RestoreGrantClaim {
            commit_ref: commit.commit_ref.as_str().to_string(),
            namespace_id: "continuity.personal.alice".to_string(),
            requester_ref: b3('1'),
            authority_grant_ref: b3('f'),
            granted_at_tick: ticks.granted_at_tick,
            expires_at_tick: ticks.expires_at_tick,
        },
        &auth_verifier,
        ticks.now_tick,
    )
    .expect("mint restore authority witness");
    let schema = admit_restore_schema(
        &RestoreSchemaClaim {
            commit_ref: commit.commit_ref.as_str().to_string(),
            profile_ref: commit.core.profile.profile_ref.as_str().to_string(),
            schema_id: "molten-world-commit-v1".to_string(),
            schema_digest_ref: b3('2'),
        },
        &TestRestoreSchemaVerifier,
    )
    .expect("mint restore schema witness");
    debug_assert_eq!(auth.commit_ref(), commit.commit_ref.as_str());
    debug_assert_eq!(schema.commit_ref(), commit.commit_ref.as_str());
    (auth, schema)
}

pub fn build_closure_request(commit: &CanonicalCheckpointCommit) -> molten_core::world_commit::ClosureRequest {
    molten_core::world_commit::ClosureRequest {
        commit_ref: commit.commit_ref.clone(),
        core: commit.core.clone(),
        roots: commit
            .core
            .roots
            .iter()
            .cloned()
            .map(|root| molten_core::world_commit::RootClosureObservation {
                root,
                object_present: true,
                identity_matches: true,
                schema_matches: true,
            })
            .collect(),
        parent_graph: Vec::new(),
        bounds: molten_core::world_commit::RevisionBounds::default(),
    }
}

fn logical_observations(prolly_root_ref: &str, durable_rev: u64) -> Vec<molten_core::world_commit::RootObservation> {
    molten_core::world_commit::SnapshotProfileKind::Logical
        .required_roots()
        .iter()
        .copied()
        .enumerate()
        .map(|(idx, kind)| {
            let ref_str = if kind == molten_core::world_commit::RootKind::DurableState {
                prolly_root_ref.to_string()
            } else {
                b3_id((idx as u64).saturating_add(1))
            };
            let stability = if kind == molten_core::world_commit::RootKind::DurableState {
                molten_core::world_commit::ObservationStability::Mutable(
                    molten_core::world_commit::RevisionFence::new(
                        molten_core::world_commit::RootKind::DurableState,
                        "prolly-continuity-head",
                        durable_rev,
                    )
                    .expect("fence"),
                )
            } else {
                molten_core::world_commit::ObservationStability::Immutable
            };
            molten_core::world_commit::RootObservation {
                root: molten_core::world_commit::RevisionRootRef::parse(kind, ref_str).expect("valid world root"),
                source_kind: kind,
                schema_validated: true,
                stability,
                durable: true,
                inventory_complete: true,
            }
        })
        .collect()
}

pub fn valid_capture_request(kind: CheckpointKind, recheck_rev: u64) -> CheckpointSealRequest {
    let prolly_root = b3('a');
    let observations = logical_observations(&prolly_root, 7);
    let request = CheckpointSealRequest {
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
        capture_request: molten_core::world_commit::RecordRequest {
            version: molten_core::world_commit::RevisionVersion::V1,
            profile: molten_core::world_commit::SnapshotProfile {
                kind: molten_core::world_commit::SnapshotProfileKind::Logical,
                profile_ref: molten_core::world_commit::SnapshotProfileRef::new(b3_id(99)).expect("profile ref"),
                cohort_ref: None,
            },
            parents: Vec::new(),
            observations,
            bounds: molten_core::world_commit::RevisionBounds::default(),
        },
        rechecks: vec![molten_core::world_commit::RevisionRecheck {
            root_kind: molten_core::world_commit::RootKind::DurableState,
            source_id: "prolly-continuity-head".to_string(),
            current_revision: recheck_rev,
            inventory_complete: true,
        }],
    };
    debug_assert!(!request.prolly_nodes.is_empty());
    debug_assert!(!request.mantle_blobs.is_empty());
    request
}
