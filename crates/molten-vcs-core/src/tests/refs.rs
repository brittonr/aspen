use alloc::string::ToString;

struct AdvanceSpec {
    log_index: u64,
    ref_name: &'static str,
    expected_old: Option<crate::model::ContentDigest>,
    new_commit: crate::model::ContentDigest,
    proof_bundle: Option<crate::state_machine::ProofCarryingMergeBundle>,
    allow_force: bool,
}

struct CommitSummary<'a> {
    author: &'a str,
    message: &'a str,
}

fn make_commit(
    parents: alloc::vec::Vec<crate::model::ContentDigest>,
    tree_digest: crate::model::ContentDigest,
    summary: CommitSummary<'_>,
) -> crate::model::CommitRecord {
    crate::model::CommitRecord::new(crate::RevisionDraft {
        parents,
        tree_digest,
        author: summary.author.to_string(),
        timestamp_epoch: 1_700_000_001,
        message: summary.message.to_string(),
        git_oid: None,
    })
    .expect("commit")
}

fn setup_commit_graph() -> (
    crate::state_machine::RepositoryStateMachine,
    crate::model::CommitRecord,
    crate::model::CommitRecord,
    crate::model::CommitRecord,
) {
    let mut sm = crate::state_machine::RepositoryStateMachine::default();
    let tree = crate::model::TreeSnapshot::from_entries(alloc::vec![]).expect("empty tree");
    let commit1 = make_commit(alloc::vec![], tree.digest.clone(), CommitSummary {
        author: "alice <alice@onix.dev>",
        message: "initial",
    });
    let commit2 = make_commit(alloc::vec![commit1.commit_digest.clone()], tree.digest.clone(), CommitSummary {
        author: "alice <alice@onix.dev>",
        message: "second",
    });
    let diverged = make_commit(alloc::vec![], tree.digest, CommitSummary {
        author: "mallory <mallory@onix.dev>",
        message: "diverged",
    });

    for (log_index, commit) in [(1, &commit1), (2, &commit2), (3, &diverged)] {
        sm.apply_committed(
            crate::state_machine::LogPosition { log_index, term: 1 },
            crate::state_machine::RepositoryCommand::RegisterCommit { commit: commit.clone() },
        )
        .expect("register commit");
    }
    assert_eq!(sm.last_applied_index, 3);
    assert!(sm.is_ancestor(&commit1.commit_digest, &commit2.commit_digest));
    (sm, commit1, commit2, diverged)
}

fn apply_advance(
    sm: &mut crate::state_machine::RepositoryStateMachine,
    spec: AdvanceSpec,
) -> Result<crate::state_machine::ApplyReceipt, crate::state_machine::StateError> {
    sm.apply_committed(
        crate::state_machine::LogPosition {
            log_index: spec.log_index,
            term: 1,
        },
        crate::state_machine::RepositoryCommand::AdvanceRef {
            repo: "OnixResearch/aspen".to_string(),
            ref_name: spec.ref_name.to_string(),
            expected_old: spec.expected_old,
            new_commit: spec.new_commit,
            proof_bundle: spec.proof_bundle,
            allow_force: spec.allow_force,
            touched_paths: alloc::vec![],
        },
    )
}

fn verify_protected_main_denials(
    sm: &mut crate::state_machine::RepositoryStateMachine,
    commit1: &crate::model::CommitRecord,
    commit2: &crate::model::CommitRecord,
    diverged: &crate::model::CommitRecord,
) {
    let err = apply_advance(sm, AdvanceSpec {
        log_index: 4,
        ref_name: "refs/heads/main",
        expected_old: None,
        new_commit: commit1.commit_digest.clone(),
        proof_bundle: None,
        allow_force: false,
    })
    .expect_err("missing proof must fail closed");
    assert!(matches!(err, crate::state_machine::StateError::ProtectedBranchProofMissing { .. }));
    assert_eq!(sm.last_applied_index, 3);

    apply_advance(sm, AdvanceSpec {
        log_index: 4,
        ref_name: "refs/heads/main",
        expected_old: None,
        new_commit: commit1.commit_digest.clone(),
        proof_bundle: Some(super::valid_bundle()),
        allow_force: false,
    })
    .expect("valid proof initializes main");

    let cas_err = apply_advance(sm, AdvanceSpec {
        log_index: 5,
        ref_name: "refs/heads/main",
        expected_old: None,
        new_commit: commit2.commit_digest.clone(),
        proof_bundle: Some(super::valid_bundle()),
        allow_force: false,
    })
    .expect_err("stale CAS rejected");
    assert!(matches!(cas_err, crate::state_machine::StateError::CasMismatch { .. }));

    let nff_err = apply_advance(sm, AdvanceSpec {
        log_index: 5,
        ref_name: "refs/heads/main",
        expected_old: Some(commit1.commit_digest.clone()),
        new_commit: diverged.commit_digest.clone(),
        proof_bundle: Some(super::valid_bundle()),
        allow_force: true,
    })
    .expect_err("non-ff on protected main rejected");
    assert!(matches!(nff_err, crate::state_machine::StateError::NonFastForward { .. }));
}

fn verify_grant_revocation_and_dev_force(
    sm: &mut crate::state_machine::RepositoryStateMachine,
    commit1: &crate::model::CommitRecord,
    commit2: &crate::model::CommitRecord,
    diverged: &crate::model::CommitRecord,
) {
    let revoked_bundle = super::valid_bundle();
    sm.apply_committed(
        crate::state_machine::LogPosition { log_index: 5, term: 1 },
        crate::state_machine::RepositoryCommand::RevokeUcanGrant {
            grant_digest: revoked_bundle.ucan_grant_digest.clone(),
        },
    )
    .expect("revoke grant");
    let revoked_err = apply_advance(sm, AdvanceSpec {
        log_index: 6,
        ref_name: "refs/heads/main",
        expected_old: Some(commit1.commit_digest.clone()),
        new_commit: commit2.commit_digest.clone(),
        proof_bundle: Some(revoked_bundle),
        allow_force: false,
    })
    .expect_err("revoked grant rejected");
    assert!(matches!(revoked_err, crate::state_machine::StateError::RevokedUcanGrant { .. }));

    let mut fresh_bundle = super::valid_bundle();
    fresh_bundle.ucan_grant_digest = super::digest("ucan-grant-fresh");
    let receipt = apply_advance(sm, AdvanceSpec {
        log_index: 6,
        ref_name: "refs/heads/main",
        expected_old: Some(commit1.commit_digest.clone()),
        new_commit: commit2.commit_digest.clone(),
        proof_bundle: Some(fresh_bundle),
        allow_force: false,
    })
    .expect("valid fast-forward with fresh proof succeeds");
    assert!(matches!(
        receipt.outcome,
        crate::state_machine::ApplyOutcome::RefAdvanced { ref new_commit, .. } if *new_commit == commit2.commit_digest
    ));

    apply_advance(sm, AdvanceSpec {
        log_index: 7,
        ref_name: "refs/heads/dev",
        expected_old: None,
        new_commit: commit1.commit_digest.clone(),
        proof_bundle: None,
        allow_force: false,
    })
    .expect("create dev branch");
    assert!(
        apply_advance(sm, AdvanceSpec {
            log_index: 8,
            ref_name: "refs/heads/dev",
            expected_old: Some(commit1.commit_digest.clone()),
            new_commit: diverged.commit_digest.clone(),
            proof_bundle: None,
            allow_force: false,
        })
        .is_err()
    );
    apply_advance(sm, AdvanceSpec {
        log_index: 8,
        ref_name: "refs/heads/dev",
        expected_old: Some(commit1.commit_digest.clone()),
        new_commit: diverged.commit_digest.clone(),
        proof_bundle: None,
        allow_force: true,
    })
    .expect("explicit force on non-protected dev branch succeeds");
}

#[test]
fn proof_carrying_main_enforces_bundle_cas_and_fast_forward() {
    let (mut sm, commit1, commit2, diverged) = setup_commit_graph();
    verify_protected_main_denials(&mut sm, &commit1, &commit2, &diverged);
    verify_grant_revocation_and_dev_force(&mut sm, &commit1, &commit2, &diverged);
}

#[test]
fn protected_path_requires_se_approval() {
    let mut policy = crate::state_machine::ProtectedBranchPolicy::default();
    policy.protected_path_prefixes.insert("cairn-policy".to_string());
    let mut sm = crate::state_machine::RepositoryStateMachine::new(policy);

    let err = sm
        .apply_committed(
            crate::state_machine::LogPosition { log_index: 1, term: 1 },
            crate::state_machine::RepositoryCommand::AdvanceRef {
                repo: "OnixResearch/aspen".to_string(),
                ref_name: "refs/heads/main".to_string(),
                expected_old: None,
                new_commit: super::digest("commit-se"),
                proof_bundle: Some(super::valid_bundle()),
                allow_force: false,
                touched_paths: alloc::vec!["cairn-policy/rules.ncl".to_string()],
            },
        )
        .expect_err("missing SE approval rejected");
    assert!(matches!(err, crate::state_machine::StateError::ProtectedPathApprovalMissing { .. }));

    let mut approved = super::valid_bundle();
    approved.se_approval_digest = Some(super::digest("se-approval-1"));
    sm.apply_committed(
        crate::state_machine::LogPosition { log_index: 1, term: 1 },
        crate::state_machine::RepositoryCommand::AdvanceRef {
            repo: "OnixResearch/aspen".to_string(),
            ref_name: "refs/heads/main".to_string(),
            expected_old: None,
            new_commit: super::digest("commit-se"),
            proof_bundle: Some(approved),
            allow_force: false,
            touched_paths: alloc::vec!["cairn-policy/rules.ncl".to_string()],
        },
    )
    .expect("SE-approved merge succeeds");
}

#[test]
fn unregistered_commit_cannot_bypass_fast_forward_and_bootstrap_ref_cannot_overwrite() {
    let mut sm = crate::state_machine::RepositoryStateMachine::default();
    let c1 = super::digest("unregistered-commit-1");
    let c2 = super::digest("unregistered-commit-2");

    apply_advance(&mut sm, AdvanceSpec {
        log_index: 1,
        ref_name: "refs/heads/main",
        expected_old: None,
        new_commit: c1.clone(),
        proof_bundle: Some(super::valid_bundle()),
        allow_force: false,
    })
    .expect("initialize main");

    let err = apply_advance(&mut sm, AdvanceSpec {
        log_index: 2,
        ref_name: "refs/heads/main",
        expected_old: Some(c1.clone()),
        new_commit: c2.clone(),
        proof_bundle: Some(super::valid_bundle()),
        allow_force: true,
    })
    .expect_err("unregistered commit must not bypass fast-forward");
    assert!(matches!(err, crate::state_machine::StateError::NonFastForward { .. }));

    let overwrite_err = sm
        .apply_committed(
            crate::state_machine::LogPosition { log_index: 2, term: 1 },
            crate::state_machine::RepositoryCommand::BootstrapImportRef {
                repo: "OnixResearch/aspen".to_string(),
                ref_name: "refs/heads/main".to_string(),
                commit_digest: c2,
                git_oid: "a".repeat(40),
            },
        )
        .expect_err("BootstrapImportRef must fail closed on existing ref");
    assert!(matches!(
        overwrite_err,
        crate::state_machine::StateError::RefAlreadyExists { ref existing_commit, .. } if *existing_commit == c1
    ));
}
