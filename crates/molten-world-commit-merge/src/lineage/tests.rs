use super::*;

fn hex_hash(label: &str) -> String {
    blake3::hash(label.as_bytes()).to_hex().to_string()
}

fn content_ref(label: &str) -> String {
    format!("blake3:{}", hex_hash(label))
}

fn make_revision(
    label: &str,
    parents: Vec<molten_core::world_commit::WorldCommitRef>,
) -> crate::world_commit::CanonicalRevision {
    let profile = molten_core::world_commit::SnapshotProfile {
        kind: molten_core::world_commit::SnapshotProfileKind::Logical,
        profile_ref: molten_core::world_commit::SnapshotProfileRef::new(content_ref("wave9-profile"))
            .expect("profile ref"),
        cohort_ref: None,
    };
    let observations = profile
        .kind
        .required_roots()
        .iter()
        .map(|kind| {
            let value = molten_preserves_shell::record("world-root-fixture-v1", vec![
                molten_preserves_shell::string(kind.as_str()),
                molten_preserves_shell::string(format!("{label}-{}", kind.as_str())),
            ]);
            let bytes = molten_preserves_shell::canonical_bytes(&value).expect("bytes");
            molten_core::world_commit::RootObservation {
                root: molten_core::world_commit::RevisionRootRef::parse(
                    *kind,
                    molten_preserves_shell::content_ref_from_bytes(&bytes),
                )
                .expect("typed root"),
                source_kind: *kind,
                schema_validated: true,
                stability: molten_core::world_commit::ObservationStability::Mutable(
                    molten_core::world_commit::RevisionFence::new(*kind, format!("{}-source", kind.as_str()), 1)
                        .expect("fence"),
                ),
                durable: false,
                inventory_complete: true,
            }
        })
        .collect();
    let bounds = molten_core::world_commit::RevisionBounds {
        max_parents: molten_core::world_commit::MAX_WORLD_COMMIT_PARENTS,
        max_roots: molten_core::world_commit::MAX_WORLD_COMMIT_ROOTS,
        max_revision_fences: molten_core::world_commit::MAX_WORLD_COMMIT_REVISION_FENCES,
        max_closure_objects: molten_core::world_commit::MAX_WORLD_COMMIT_CLOSURE_OBJECTS,
    };
    let request = molten_core::world_commit::RecordRequest {
        version: molten_core::world_commit::RevisionVersion::V1,
        profile,
        parents,
        observations,
        bounds: bounds.clone(),
    };
    let plan = molten_core::world_commit::plan_record(&request).expect("plan capture");
    let revision = crate::world_commit::canonical_revision(&plan.core, &bounds).expect("canonical world commit");
    assert!(!revision.bytes.is_empty());
    assert!(!revision.commit_ref.as_str().is_empty());
    revision
}

struct LiveTestWitness {
    observed_head: Option<molten_core::world_commit::WorldCommitRef>,
    rechecked: bool,
}

impl FreshAdmissionPort for LiveTestWitness {
    fn recheck_fresh_admission(
        &mut self,
        _commit: &crate::world_commit::CanonicalRevision,
        _derivation: &MantleCodePolicyDerivation,
    ) -> molten_node_host::error::Result<FreshAdmissionWitness> {
        Ok(FreshAdmissionWitness {
            branch_id: "prod/aspen-world-main".to_string(),
            witness_policy_ref: content_ref("basalt-witness-policy-v1"),
            authority_ref: content_ref("ucan-live-branch-authority-v1"),
            authentication_ref: content_ref("ed25519-quorum-auth-v1"),
            observed_head_commit: self.observed_head.clone(),
            rechecked_independently: self.rechecked,
            witnessed_at_tick: 42,
        })
    }
}

// r[verify aspen.w9.witnessed_world_commits]
#[test]
fn witnessed_functional_revision_binds_mantle_derivation_and_fresh_admission() {
    let parent_commit = make_revision("gen-1", Vec::new());
    let next_commit = make_revision("gen-2", vec![parent_commit.commit_ref.clone()]);

    let derivation = MantleCodePolicyDerivation::seal(
        hex_hash("mantle-code-tree-v2"),
        hex_hash("basalt-policy-tree-v2"),
        hex_hash("hermetic-recipe-v2"),
        hex_hash("tool-closure-v2"),
        REQUIRED_UKI_THRESHOLD_STATUS_LINE,
    )
    .expect("valid derivation");

    let mut witness = LiveTestWitness {
        observed_head: Some(parent_commit.commit_ref),
        rechecked: true,
    };

    let promoted = promote_with_fresh_admission(
        &mut witness,
        &next_commit,
        &derivation,
        &hex_hash("prolly-cutoff-receipt-v2"),
        Some(&hex_hash("cell-migration-rollback-proof-v2")),
    )
    .expect("witnessed world promotion must succeed");

    assert_eq!(promoted.commit_ref, next_commit.commit_ref);
    assert_eq!(promoted.derivation_id, derivation.derivation_id);
    assert_eq!(promoted.branch_id, "prod/aspen-world-main");
    verify_witnessed_functional_revision(&promoted, &next_commit).expect("verify promotion");
}

// r[verify aspen.w9.witnessed_world_commits]
#[test]
fn unattested_uki_unverified_witness_and_missing_causal_parent_fail_closed() {
    // 1. Unattested UKI status fails closed.
    let unattested = MantleCodePolicyDerivation::seal(
        hex_hash("code"),
        hex_hash("policy"),
        hex_hash("recipe"),
        hex_hash("tool"),
        "UKI_THRESHOLD_STATUS=UNAPPROVED_UKI_REJECTED",
    );
    assert!(unattested.is_err());

    let derivation = MantleCodePolicyDerivation::seal(
        hex_hash("code"),
        hex_hash("policy"),
        hex_hash("recipe"),
        hex_hash("tool"),
        REQUIRED_UKI_THRESHOLD_STATUS_LINE,
    )
    .expect("derivation");

    let parent_commit = make_revision("gen-1", Vec::new());
    let unanchored_commit = make_revision("gen-2-unanchored", Vec::new());

    // 2. Witness without independent recheck fails closed.
    let mut unverified_witness = LiveTestWitness {
        observed_head: None,
        rechecked: false,
    };
    assert!(
        promote_with_fresh_admission(
            &mut unverified_witness,
            &unanchored_commit,
            &derivation,
            &hex_hash("prolly"),
            None,
        )
        .is_err()
    );

    // 3. Observed branch head missing from commit parents fails closed.
    let mut head_witness = LiveTestWitness {
        observed_head: Some(parent_commit.commit_ref),
        rechecked: true,
    };
    assert!(
        promote_with_fresh_admission(&mut head_witness, &unanchored_commit, &derivation, &hex_hash("prolly"), None,)
            .is_err()
    );
}
