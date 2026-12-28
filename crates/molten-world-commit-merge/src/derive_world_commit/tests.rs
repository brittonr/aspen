use molten_core::world_commit::CaptureRequest;
use molten_core::world_commit::ObservationStability;
use molten_core::world_commit::RevisionFence;
use molten_core::world_commit::RootObservation;
use molten_core::world_commit::SnapshotProfile;
use molten_core::world_commit::SnapshotProfileKind;
use molten_core::world_commit::SnapshotProfileRef;
use molten_core::world_commit::WorldCommitBounds;
use molten_core::world_commit::WorldCommitRef;
use molten_core::world_commit::WorldCommitVersion;
use molten_core::world_commit::WorldRootRef;
use molten_core::world_commit::plan_capture;
use molten_node_host::error::Result;

use super::*;
use crate::world_commit::CanonicalWorldCommit;
use crate::world_commit::canonical_world_commit;

fn hex_hash(label: &str) -> String {
    blake3::hash(label.as_bytes()).to_hex().to_string()
}

fn content_ref(label: &str) -> String {
    format!("blake3:{}", hex_hash(label))
}

fn make_commit(label: &str, parents: Vec<WorldCommitRef>) -> CanonicalWorldCommit {
    let profile = SnapshotProfile {
        kind: SnapshotProfileKind::Logical,
        profile_ref: SnapshotProfileRef::new(content_ref("wave9-profile")).expect("profile ref"),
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
            RootObservation {
                root: WorldRootRef::parse(*kind, molten_preserves_shell::content_ref_from_bytes(&bytes))
                    .expect("typed root"),
                source_kind: *kind,
                schema_validated: true,
                stability: ObservationStability::Mutable(
                    RevisionFence::new(*kind, format!("{}-source", kind.as_str()), 1).expect("fence"),
                ),
                durable: false,
                inventory_complete: true,
            }
        })
        .collect();
    let bounds = WorldCommitBounds {
        max_parents: molten_core::world_commit::MAX_WORLD_COMMIT_PARENTS,
        max_roots: molten_core::world_commit::MAX_WORLD_COMMIT_ROOTS,
        max_revision_fences: molten_core::world_commit::MAX_WORLD_COMMIT_REVISION_FENCES,
        max_closure_objects: molten_core::world_commit::MAX_WORLD_COMMIT_CLOSURE_OBJECTS,
    };
    let request = CaptureRequest {
        version: WorldCommitVersion::V1,
        profile,
        parents,
        observations,
        bounds: bounds.clone(),
    };
    let plan = plan_capture(&request).expect("plan capture");
    canonical_world_commit(&plan.core, &bounds).expect("canonical world commit")
}

struct LiveTestWitness {
    observed_head: Option<WorldCommitRef>,
    rechecked: bool,
}

impl FreshAdmissionPort for LiveTestWitness {
    fn recheck_fresh_admission(
        &mut self,
        _commit: &CanonicalWorldCommit,
        _derivation: &MantleCodePolicyDerivation,
    ) -> Result<FreshAdmissionWitness> {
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
fn witnessed_functional_world_commit_binds_mantle_derivation_and_fresh_admission() {
    let parent_commit = make_commit("gen-1", Vec::new());
    let next_commit = make_commit("gen-2", vec![parent_commit.commit_ref.clone()]);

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
    verify_witnessed_functional_world_commit(&promoted, &next_commit).expect("verify promotion");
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

    let parent_commit = make_commit("gen-1", Vec::new());
    let unanchored_commit = make_commit("gen-2-unanchored", Vec::new());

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
