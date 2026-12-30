use alloc::string::ToString;

fn digest(label: &str) -> crate::model::VcsDigest {
    crate::model::VcsDigest::of_bytes(label.as_bytes())
}

fn valid_bundle() -> crate::state_machine::ProofCarryingMergeBundle {
    crate::state_machine::ProofCarryingMergeBundle {
        cairn_receipt_blake3: digest("cairn-receipt-1"),
        octet_receipt_blake3: digest("octet-receipt-1"),
        valence_receipt_blake3: Some(digest("valence-receipt-1")),
        ucan_grant_digest: digest("ucan-grant-1"),
        se_approval_digest: None,
    }
}

#[test]
fn digest_validation_rejects_uppercase_short_and_non_hex() {
    let valid = digest("hello");
    assert_eq!(crate::model::VcsDigest::parse(valid.as_str()), Ok(valid.clone()));
    assert!(crate::model::VcsDigest::parse(&valid.as_str().to_uppercase()).is_err());
    assert!(crate::model::VcsDigest::parse("abcd").is_err());
    let mut bad = valid.as_str().to_string();
    bad.pop();
    bad.push('g');
    assert!(crate::model::VcsDigest::parse(&bad).is_err());

    // Deserialization must fail closed on invalid digest strings.
    let bad_json = "\"NOT_A_VALID_DIGEST\"";
    assert!(serde_json::from_str::<crate::model::VcsDigest>(bad_json).is_err());
}

#[test]
fn path_validation_rejects_traversal_and_malformed_paths() {
    assert!(crate::model::validate_relative_path("src/lib.rs").is_ok());
    assert!(crate::model::validate_relative_path("a/b/c.txt").is_ok());
    assert!(crate::model::validate_relative_path(".gitignore").is_ok());

    for bad in [
        "",
        ".",
        "..",
        "./src/lib.rs",
        "src/../lib.rs",
        "src/./lib.rs",
        "/etc/passwd",
        "src/",
        "src//lib.rs",
        "src\\lib.rs",
        "src/\0lib.rs",
        "src/\nlib.rs",
    ] {
        assert!(crate::model::validate_relative_path(bad).is_err(), "expected invalid path to be rejected: {bad:?}");
    }
}

#[test]
fn tree_digest_is_order_independent_and_rejects_duplicates() {
    let b1 = crate::model::VcsBlob::from_bytes(b"alpha".to_vec());
    let b2 = crate::model::VcsBlob::from_bytes(b"beta".to_vec());
    b1.verify().expect("blob 1 verify");
    b2.verify().expect("blob 2 verify");

    let e1 = crate::model::VcsTreeEntry::new(
        "a/first.txt".to_string(),
        b1.digest.clone(),
        crate::model::VcsFileMode::Regular,
        5,
    )
    .expect("entry 1");
    let e2 = crate::model::VcsTreeEntry::new(
        "b/second.sh".to_string(),
        b2.digest.clone(),
        crate::model::VcsFileMode::Executable,
        4,
    )
    .expect("entry 2");

    let d_forward = crate::model::compute_tree_digest(&[e1.clone(), e2.clone()]).expect("forward digest");
    let d_reverse = crate::model::compute_tree_digest(&[e2.clone(), e1.clone()]).expect("reverse digest");
    assert_eq!(d_forward, d_reverse);

    let dup_err = crate::model::compute_tree_digest(&[e1.clone(), e1]).expect_err("duplicate path rejected");
    assert!(matches!(dup_err, crate::model::VcsModelError::DuplicateTreePath { .. }));
}

#[test]
fn proof_carrying_main_enforces_bundle_cas_and_fast_forward() {
    let mut sm = crate::state_machine::VcsStateMachine::default();
    let tree1 = crate::model::VcsTree::from_entries(alloc::vec![]).expect("empty tree 1");
    let commit1 = crate::model::VcsCommit::new(crate::VcsRevisionDraft {
        parents: alloc::vec![],
        tree_digest: tree1.digest.clone(),
        author: "alice <alice@onix.dev>".to_string(),
        timestamp_epoch: 1_700_000_001,
        message: "initial".to_string(),
        git_oid: None,
    })
    .expect("commit1");
    let commit2 = crate::model::VcsCommit::new(crate::VcsRevisionDraft {
        parents: alloc::vec![commit1.commit_digest.clone()],
        tree_digest: tree1.digest.clone(),
        author: "alice <alice@onix.dev>".to_string(),
        timestamp_epoch: 1_700_000_002,
        message: "second".to_string(),
        git_oid: None,
    })
    .expect("commit2");
    let commit_diverged = crate::model::VcsCommit::new(crate::VcsRevisionDraft {
        parents: alloc::vec![],
        tree_digest: tree1.digest.clone(),
        author: "mallory <mallory@onix.dev>".to_string(),
        timestamp_epoch: 1_700_000_003,
        message: "diverged".to_string(),
        git_oid: None,
    })
    .expect("commit diverged");

    sm.apply_committed(1, 1, crate::state_machine::VcsCommand::RegisterCommit {
        commit: commit1.clone(),
    })
    .expect("reg c1");
    sm.apply_committed(2, 1, crate::state_machine::VcsCommand::RegisterCommit {
        commit: commit2.clone(),
    })
    .expect("reg c2");
    sm.apply_committed(3, 1, crate::state_machine::VcsCommand::RegisterCommit {
        commit: commit_diverged.clone(),
    })
    .expect("reg c_div");

    // 1. Protected `refs/heads/main` MUST reject missing proof bundle.
    let err = sm
        .apply_committed(4, 1, crate::state_machine::VcsCommand::AdvanceRef {
            repo: "OnixResearch/aspen".to_string(),
            ref_name: "refs/heads/main".to_string(),
            expected_old: None,
            new_commit: commit1.commit_digest.clone(),
            proof_bundle: None,
            allow_force: false,
            touched_paths: alloc::vec![],
        })
        .expect_err("missing proof must fail closed");
    assert!(matches!(err, crate::state_machine::VcsStateError::ProtectedBranchProofMissing { .. }));
    assert_eq!(sm.last_applied_index, 3);

    // 2. Valid proof bundle initializes `refs/heads/main`.
    sm.apply_committed(4, 1, crate::state_machine::VcsCommand::AdvanceRef {
        repo: "OnixResearch/aspen".to_string(),
        ref_name: "refs/heads/main".to_string(),
        expected_old: None,
        new_commit: commit1.commit_digest.clone(),
        proof_bundle: Some(valid_bundle()),
        allow_force: false,
        touched_paths: alloc::vec![],
    })
    .expect("valid proof initializes main");

    // 3. Stale `expected_old` MUST fail closed with CasMismatch.
    let cas_err = sm
        .apply_committed(5, 1, crate::state_machine::VcsCommand::AdvanceRef {
            repo: "OnixResearch/aspen".to_string(),
            ref_name: "refs/heads/main".to_string(),
            expected_old: None,
            new_commit: commit2.commit_digest.clone(),
            proof_bundle: Some(valid_bundle()),
            allow_force: false,
            touched_paths: alloc::vec![],
        })
        .expect_err("stale CAS rejected");
    assert!(matches!(cas_err, crate::state_machine::VcsStateError::CasMismatch { .. }));

    // 4. Non-fast-forward on protected branch MUST fail closed even with `allow_force: true`.
    let nff_err = sm
        .apply_committed(5, 1, crate::state_machine::VcsCommand::AdvanceRef {
            repo: "OnixResearch/aspen".to_string(),
            ref_name: "refs/heads/main".to_string(),
            expected_old: Some(commit1.commit_digest.clone()),
            new_commit: commit_diverged.commit_digest.clone(),
            proof_bundle: Some(valid_bundle()),
            allow_force: true,
            touched_paths: alloc::vec![],
        })
        .expect_err("non-ff on protected main rejected");
    assert!(matches!(nff_err, crate::state_machine::VcsStateError::NonFastForward { .. }));

    // 5. Revoked UCAN grant MUST fail closed.
    let revoked_bundle = valid_bundle();
    sm.apply_committed(5, 1, crate::state_machine::VcsCommand::RevokeUcanGrant {
        grant_digest: revoked_bundle.ucan_grant_digest.clone(),
    })
    .expect("revoke grant");
    let revoked_err = sm
        .apply_committed(6, 1, crate::state_machine::VcsCommand::AdvanceRef {
            repo: "OnixResearch/aspen".to_string(),
            ref_name: "refs/heads/main".to_string(),
            expected_old: Some(commit1.commit_digest.clone()),
            new_commit: commit2.commit_digest.clone(),
            proof_bundle: Some(revoked_bundle),
            allow_force: false,
            touched_paths: alloc::vec![],
        })
        .expect_err("revoked grant rejected");
    assert!(matches!(revoked_err, crate::state_machine::VcsStateError::RevokedUcanGrant { .. }));

    // 6. Fresh non-revoked proof bundle succeeds on fast-forward update!
    let mut fresh_bundle = valid_bundle();
    fresh_bundle.ucan_grant_digest = digest("ucan-grant-fresh");
    let receipt = sm
        .apply_committed(6, 1, crate::state_machine::VcsCommand::AdvanceRef {
            repo: "OnixResearch/aspen".to_string(),
            ref_name: "refs/heads/main".to_string(),
            expected_old: Some(commit1.commit_digest.clone()),
            new_commit: commit2.commit_digest.clone(),
            proof_bundle: Some(fresh_bundle),
            allow_force: false,
            touched_paths: alloc::vec![],
        })
        .expect("valid fast-forward with fresh proof succeeds");
    assert!(matches!(
        receipt.outcome,
        crate::state_machine::VcsApplyOutcome::RefAdvanced { ref new_commit, .. } if *new_commit == commit2.commit_digest
    ));

    // 7. Non-protected branch allows force update only when `allow_force: true`.
    sm.apply_committed(7, 1, crate::state_machine::VcsCommand::AdvanceRef {
        repo: "OnixResearch/aspen".to_string(),
        ref_name: "refs/heads/dev".to_string(),
        expected_old: None,
        new_commit: commit1.commit_digest.clone(),
        proof_bundle: None,
        allow_force: false,
        touched_paths: alloc::vec![],
    })
    .expect("create dev branch");
    assert!(
        sm.apply_committed(8, 1, crate::state_machine::VcsCommand::AdvanceRef {
            repo: "OnixResearch/aspen".to_string(),
            ref_name: "refs/heads/dev".to_string(),
            expected_old: Some(commit1.commit_digest.clone()),
            new_commit: commit_diverged.commit_digest.clone(),
            proof_bundle: None,
            allow_force: false,
            touched_paths: alloc::vec![],
        },)
            .is_err()
    );
    sm.apply_committed(8, 1, crate::state_machine::VcsCommand::AdvanceRef {
        repo: "OnixResearch/aspen".to_string(),
        ref_name: "refs/heads/dev".to_string(),
        expected_old: Some(commit1.commit_digest),
        new_commit: commit_diverged.commit_digest,
        proof_bundle: None,
        allow_force: true,
        touched_paths: alloc::vec![],
    })
    .expect("explicit force on non-protected dev branch succeeds");
}

#[test]
fn protected_path_requires_se_approval() {
    let mut policy = crate::state_machine::ProtectedBranchPolicy::default();
    policy.protected_path_prefixes.insert("cairn-policy".to_string());
    let mut sm = crate::state_machine::VcsStateMachine::new(policy);

    let err = sm
        .apply_committed(1, 1, crate::state_machine::VcsCommand::AdvanceRef {
            repo: "OnixResearch/aspen".to_string(),
            ref_name: "refs/heads/main".to_string(),
            expected_old: None,
            new_commit: digest("commit-se"),
            proof_bundle: Some(valid_bundle()),
            allow_force: false,
            touched_paths: alloc::vec!["cairn-policy/rules.ncl".to_string()],
        })
        .expect_err("missing SE approval rejected");
    assert!(matches!(err, crate::state_machine::VcsStateError::ProtectedPathApprovalMissing { .. }));

    let mut approved = valid_bundle();
    approved.se_approval_digest = Some(digest("se-approval-1"));
    sm.apply_committed(1, 1, crate::state_machine::VcsCommand::AdvanceRef {
        repo: "OnixResearch/aspen".to_string(),
        ref_name: "refs/heads/main".to_string(),
        expected_old: None,
        new_commit: digest("commit-se"),
        proof_bundle: Some(approved),
        allow_force: false,
        touched_paths: alloc::vec!["cairn-policy/rules.ncl".to_string()],
    })
    .expect("SE-approved merge succeeds");
}

#[test]
fn multi_host_concurrent_jj_ops_diverge_and_converge_deterministically() {
    let mut sm = crate::state_machine::VcsStateMachine::default();
    let op_base = digest("jj-op-base");
    let op_host_a = digest("jj-op-host-a");
    let op_host_b = digest("jj-op-host-b");
    let op_merge = digest("jj-op-merge");

    sm.apply_committed(1, 1, crate::state_machine::VcsCommand::AppendJjOp {
        repo: "OnixResearch/aspen".to_string(),
        op_id: op_base.clone(),
        parent_ops: alloc::vec![],
        view_digest: digest("view-0"),
        working_copy_commit: digest("wc-0"),
        origin_node: "britton-desktop".to_string(),
    })
    .expect("base op");
    assert_eq!(sm.jj_op_heads("OnixResearch/aspen"), alloc::collections::BTreeSet::from([op_base.clone()]));

    // Concurrent edits from host A and host B both building on `op_base`.
    sm.apply_committed(2, 1, crate::state_machine::VcsCommand::AppendJjOp {
        repo: "OnixResearch/aspen".to_string(),
        op_id: op_host_a.clone(),
        parent_ops: alloc::vec![op_base.clone()],
        view_digest: digest("view-a"),
        working_copy_commit: digest("wc-a"),
        origin_node: "aspen1".to_string(),
    })
    .expect("host a op");
    sm.apply_committed(3, 1, crate::state_machine::VcsCommand::AppendJjOp {
        repo: "OnixResearch/aspen".to_string(),
        op_id: op_host_b.clone(),
        parent_ops: alloc::vec![op_base],
        view_digest: digest("view-b"),
        working_copy_commit: digest("wc-b"),
        origin_node: "aspen2".to_string(),
    })
    .expect("host b op");

    // Both diverged heads are preserved conflict-free.
    assert_eq!(
        sm.jj_op_heads("OnixResearch/aspen"),
        alloc::collections::BTreeSet::from([op_host_a.clone(), op_host_b.clone()])
    );

    // Merge op referencing both heads converges cleanly to a single head.
    sm.apply_committed(4, 1, crate::state_machine::VcsCommand::AppendJjOp {
        repo: "OnixResearch/aspen".to_string(),
        op_id: op_merge.clone(),
        parent_ops: alloc::vec![op_host_a, op_host_b],
        view_digest: digest("view-merge"),
        working_copy_commit: digest("wc-merge"),
        origin_node: "britton-desktop".to_string(),
    })
    .expect("merge op");
    assert_eq!(sm.jj_op_heads("OnixResearch/aspen"), alloc::collections::BTreeSet::from([op_merge]));
}

#[test]
fn multi_actor_cob_ping_pong_succeeds_and_stale_epoch_fails_closed() {
    let mut sm = crate::state_machine::VcsStateMachine::default();
    let payload1 = r#"{"status":"open","title":"Fix sync"}"#.to_string();
    let payload2 = r#"{"status":"review","assignee":"delegate"}"#.to_string();
    let payload3 = r#"{"status":"merged","verified":true}"#.to_string();

    // Epoch 0 -> 1 by creator.
    sm.apply_committed(1, 1, crate::state_machine::VcsCommand::UpsertCob {
        repo: "OnixResearch/aspen".to_string(),
        cob_type: "cairn.change".to_string(),
        object_id: "chg-100x".to_string(),
        actor_id: "creator-node".to_string(),
        expected_epoch: 0,
        payload_digest: crate::model::VcsDigest::of_bytes(payload1.as_bytes()),
        payload_json: payload1,
    })
    .expect("epoch 0 -> 1");

    // Epoch 1 -> 2 by delegate.
    sm.apply_committed(2, 1, crate::state_machine::VcsCommand::UpsertCob {
        repo: "OnixResearch/aspen".to_string(),
        cob_type: "cairn.change".to_string(),
        object_id: "chg-100x".to_string(),
        actor_id: "delegate-node".to_string(),
        expected_epoch: 1,
        payload_digest: crate::model::VcsDigest::of_bytes(payload2.as_bytes()),
        payload_json: payload2.clone(),
    })
    .expect("epoch 1 -> 2");

    // Stale epoch 1 fails closed.
    let stale_err = sm
        .apply_committed(3, 1, crate::state_machine::VcsCommand::UpsertCob {
            repo: "OnixResearch/aspen".to_string(),
            cob_type: "cairn.change".to_string(),
            object_id: "chg-100x".to_string(),
            actor_id: "stale-actor".to_string(),
            expected_epoch: 1,
            payload_digest: crate::model::VcsDigest::of_bytes(payload2.as_bytes()),
            payload_json: payload2,
        })
        .expect_err("stale epoch rejected");
    assert!(matches!(stale_err, crate::state_machine::VcsStateError::CobEpochMismatch {
        expected: 1,
        actual: 2,
        ..
    }));

    // Epoch 2 -> 3 back to creator (ping-pong succeeds with zero ReferenceDrift!).
    let receipt = sm
        .apply_committed(3, 1, crate::state_machine::VcsCommand::UpsertCob {
            repo: "OnixResearch/aspen".to_string(),
            cob_type: "cairn.change".to_string(),
            object_id: "chg-100x".to_string(),
            actor_id: "creator-node".to_string(),
            expected_epoch: 2,
            payload_digest: crate::model::VcsDigest::of_bytes(payload3.as_bytes()),
            payload_json: payload3,
        })
        .expect("epoch 2 -> 3");
    assert!(matches!(receipt.outcome, crate::state_machine::VcsApplyOutcome::CobUpserted { new_epoch: 3, .. }));
}

#[test]
fn workspace_lease_fencing_expiration_and_snapshot_roundtrip() {
    let mut sm = crate::state_machine::VcsStateMachine::default();
    let base_commit = digest("base-commit");

    let acq = sm
        .apply_committed(1, 1, crate::state_machine::VcsCommand::AcquireWorkspaceLease {
            workspace_id: "ws-agent-1".to_string(),
            repo: "OnixResearch/aspen".to_string(),
            base_ref: "refs/heads/main".to_string(),
            base_commit: base_commit.clone(),
            agent_id: "agent-a".to_string(),
            now_tick: 100,
            lease_ttl_ticks: 50,
        })
        .expect("acquire lease");
    let fence1 = match acq.outcome {
        crate::state_machine::VcsApplyOutcome::WorkspaceLeaseAcquired { fence_token, .. } => fence_token,
        other => panic!("unexpected outcome: {other:?}"),
    };
    assert_eq!(fence1, 1);

    // Flush with wrong fence token fails closed.
    let stale_flush = sm
        .apply_committed(2, 1, crate::state_machine::VcsCommand::FlushWorkspaceOverlay {
            workspace_id: "ws-agent-1".to_string(),
            agent_id: "agent-a".to_string(),
            fence_token: 999,
            now_tick: 110,
            delta: crate::state_machine::OverlayDelta::default(),
            new_commit: digest("new-commit-1"),
        })
        .expect_err("wrong fence fails");
    assert!(matches!(stale_flush, crate::state_machine::VcsStateError::StaleFenceToken { .. }));

    // Flush at or after expiration tick fails closed.
    let expired_flush = sm
        .apply_committed(2, 1, crate::state_machine::VcsCommand::FlushWorkspaceOverlay {
            workspace_id: "ws-agent-1".to_string(),
            agent_id: "agent-a".to_string(),
            fence_token: fence1,
            now_tick: 150,
            delta: crate::state_machine::OverlayDelta::default(),
            new_commit: digest("new-commit-1"),
        })
        .expect_err("expired lease fails");
    assert!(matches!(expired_flush, crate::state_machine::VcsStateError::WorkspaceLeaseExpired { .. }));

    // Valid flush before expiry succeeds.
    let entry = crate::model::VcsTreeEntry::new(
        "src/new.rs".to_string(),
        digest("blob-new"),
        crate::model::VcsFileMode::Regular,
        12,
    )
    .expect("entry");
    let mut upserts = alloc::collections::BTreeMap::new();
    upserts.insert(entry.path.clone(), entry);
    let delta = crate::state_machine::OverlayDelta {
        upserts,
        deletes: alloc::collections::BTreeSet::new(),
    };
    sm.apply_committed(2, 1, crate::state_machine::VcsCommand::FlushWorkspaceOverlay {
        workspace_id: "ws-agent-1".to_string(),
        agent_id: "agent-a".to_string(),
        fence_token: fence1,
        now_tick: 120,
        delta,
        new_commit: digest("new-commit-1"),
    })
    .expect("valid flush succeeds");

    // Expire leases at tick 200.
    let exp = sm
        .apply_committed(3, 1, crate::state_machine::VcsCommand::ExpireWorkspaceLeases { now_tick: 200 })
        .expect("expire leases");
    assert!(matches!(
        exp.outcome,
        crate::state_machine::VcsApplyOutcome::WorkspaceLeasesExpired { ref expired_workspace_ids }
            if expired_workspace_ids == &alloc::vec!["ws-agent-1".to_string()]
    ));

    // Re-acquiring increments fence token monotonically; old fence is permanently fenced out!
    let acq2 = sm
        .apply_committed(4, 1, crate::state_machine::VcsCommand::AcquireWorkspaceLease {
            workspace_id: "ws-agent-1".to_string(),
            repo: "OnixResearch/aspen".to_string(),
            base_ref: "refs/heads/main".to_string(),
            base_commit,
            agent_id: "agent-b".to_string(),
            now_tick: 205,
            lease_ttl_ticks: 50,
        })
        .expect("reacquire after expiry");
    assert!(matches!(acq2.outcome, crate::state_machine::VcsApplyOutcome::WorkspaceLeaseAcquired {
        fence_token: 2,
        ..
    }));

    // Snapshot round-trips identically via both canonical JSON and canonical Preserves.
    let expected_digest = sm.state_digest();
    let json_bytes = sm.encode_snapshot_json().expect("encode json");
    let decoded_json = crate::state_machine::VcsStateMachine::decode_snapshot_json(&json_bytes).expect("decode json");
    assert_eq!(decoded_json, sm);
    assert_eq!(decoded_json.state_digest(), expected_digest);

    let preserves_bytes = sm.encode_snapshot_preserves().expect("encode preserves");
    let decoded_preserves =
        crate::state_machine::VcsStateMachine::decode_snapshot_preserves(&preserves_bytes).expect("decode preserves");
    assert_eq!(decoded_preserves, sm);

    // Set reconciliation delta computes exact missing local & remote sets.
    let remote = alloc::collections::BTreeSet::from([digest("remote-only"), digest("blob-new")]);
    let missing = sm.compute_missing_objects(&remote);
    assert!(missing.missing_locally.contains(&digest("remote-only")));
    assert!(!missing.missing_locally.contains(&digest("blob-new")));
    assert!(missing.missing_remotely.contains(&digest("new-commit-1")));
}

#[test]
fn acquire_workspace_lease_rejects_ttl_overflow() {
    let mut sm = crate::state_machine::VcsStateMachine::default();
    let err = sm
        .apply_committed(1, 1, crate::state_machine::VcsCommand::AcquireWorkspaceLease {
            workspace_id: "ws-overflow".to_string(),
            repo: "OnixResearch/aspen".to_string(),
            base_ref: "refs/heads/main".to_string(),
            base_commit: digest("base-commit"),
            agent_id: "agent-a".to_string(),
            now_tick: u64::MAX,
            lease_ttl_ticks: 1,
        })
        .expect_err("expires_at_tick overflow must fail closed");
    assert!(matches!(
        err,
        crate::state_machine::VcsStateError::ArithmeticOverflow { ref field } if field == "expires_at_tick"
    ));
}

#[test]
fn unregistered_commit_cannot_bypass_fast_forward_and_bootstrap_ref_cannot_overwrite() {
    let mut sm = crate::state_machine::VcsStateMachine::default();
    let c1 = digest("unregistered-commit-1");
    let c2 = digest("unregistered-commit-2");

    // Initialize refs/heads/main with a valid proof bundle.
    sm.apply_committed(1, 1, crate::state_machine::VcsCommand::AdvanceRef {
        repo: "OnixResearch/aspen".to_string(),
        ref_name: "refs/heads/main".to_string(),
        expected_old: None,
        new_commit: c1.clone(),
        proof_bundle: Some(valid_bundle()),
        allow_force: false,
        touched_paths: alloc::vec![],
    })
    .expect("initialize main");

    // Advancing to an unregistered commit without registered ancestry MUST fail closed with
    // NonFastForward even with a valid proof bundle and allow_force=true.
    let err = sm
        .apply_committed(2, 1, crate::state_machine::VcsCommand::AdvanceRef {
            repo: "OnixResearch/aspen".to_string(),
            ref_name: "refs/heads/main".to_string(),
            expected_old: Some(c1.clone()),
            new_commit: c2.clone(),
            proof_bundle: Some(valid_bundle()),
            allow_force: true,
            touched_paths: alloc::vec![],
        })
        .expect_err("unregistered commit must not bypass fast-forward");
    assert!(matches!(err, crate::state_machine::VcsStateError::NonFastForward { .. }));

    // BootstrapImportRef MUST reject overwriting an existing protected ref.
    let overwrite_err = sm
        .apply_committed(2, 1, crate::state_machine::VcsCommand::BootstrapImportRef {
            repo: "OnixResearch/aspen".to_string(),
            ref_name: "refs/heads/main".to_string(),
            commit_digest: c2,
            git_oid: "a".repeat(40),
        })
        .expect_err("BootstrapImportRef must fail closed on existing ref");
    assert!(matches!(
        overwrite_err,
        crate::state_machine::VcsStateError::RefAlreadyExists { ref existing_commit, .. } if *existing_commit == c1
    ));
}

#[test]
fn append_jj_op_rejects_self_parent_cycle() {
    let mut sm = crate::state_machine::VcsStateMachine::default();
    let op_id = digest("jj-self-cycle");
    let err = sm
        .apply_committed(1, 1, crate::state_machine::VcsCommand::AppendJjOp {
            repo: "OnixResearch/aspen".to_string(),
            op_id: op_id.clone(),
            parent_ops: alloc::vec![op_id.clone()],
            view_digest: digest("view-0"),
            working_copy_commit: digest("wc-0"),
            origin_node: "aspen1".to_string(),
        })
        .expect_err("self-parent jj op must be rejected");
    assert!(matches!(
        err,
        crate::state_machine::VcsStateError::SelfParentJjOp { op_id: ref rejected, .. } if *rejected == op_id
    ));
}
