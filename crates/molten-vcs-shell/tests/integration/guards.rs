#[test]
fn export_refuses_symlink_mode_tree_entries() {
    let tmp = tempfile::TempDir::new().expect("tempdir");
    let store = molten_vcs_shell::AspenRepositoryStore::open(tmp.path().join("store")).expect("open store");
    let blob = store.put_blob(b"/etc/passwd").expect("put symlink target blob");
    let sym_entry = molten_vcs_core::TreeEntry::new("escape".to_string(), blob, molten_vcs_core::FileMode::Symlink, 11)
        .expect("sym entry");
    let tree = molten_vcs_core::TreeSnapshot::from_entries(vec![sym_entry]).expect("tree");
    let tree_digest = store.put_tree(&tree).expect("put tree");
    let commit = molten_vcs_core::CommitRecord::new(molten_vcs_core::RevisionDraft {
        parents: vec![],
        tree_digest,
        author: "tester <tester@onix.dev>".to_string(),
        timestamp_epoch: 1_700_000_000,
        message: "symlink tree".to_string(),
        git_oid: None,
    })
    .expect("commit");
    let commit_digest = store.put_commit(&commit).expect("put commit");

    let target = tmp.path().join("export-sym");
    let err = molten_vcs_shell::export_commit_tree(
        molten_vcs_core::RefKey {
            repo: "OnixResearch/sample",
            ref_name: "refs/heads/main",
        },
        &commit_digest,
        &target,
        &store,
    )
    .expect_err("symlink mode must be refused on materialization");
    assert!(matches!(err, molten_vcs_shell::RepositoryStoreError::SymlinkRejected { .. }));
}

#[test]
fn oversized_on_disk_cas_blob_is_rejected_with_payload_too_large() {
    let tmp = tempfile::TempDir::new().expect("tempdir");
    let store = molten_vcs_shell::AspenRepositoryStore::open(tmp.path().join("store")).expect("open store");
    let digest = molten_vcs_core::ContentDigest::of_bytes(b"oversized-target");
    let blob_path = store.blob_path(&digest);
    std::fs::create_dir_all(blob_path.parent().expect("shard parent")).expect("mkdir shard");

    let file = std::fs::File::create(&blob_path).expect("create oversized blob");
    file.set_len((molten_vcs_shell::MAX_BLOB_BYTES as u64) + 4096).expect("set_len sparse");
    drop(file);

    let err = store.get_blob(&digest).expect_err("oversized CAS blob must fail closed");
    assert!(matches!(
        err,
        molten_vcs_shell::RepositoryStoreError::Model(molten_vcs_core::ModelError::PayloadTooLarge { max, .. }) if max == molten_vcs_shell::MAX_BLOB_BYTES
    ));
}

#[test]
fn import_git_repo_computes_touched_paths_and_enforces_se_approval_on_protected_paths() {
    let tmp = tempfile::TempDir::new().expect("tempdir");
    let git_repo = tmp.path().join("repo");
    std::fs::create_dir_all(&git_repo).expect("mkdir repo");
    crate::support::create_sample_git_repo(&git_repo).expect("create sample git repo");

    let store_dir = tmp.path().join("aspen-store");
    let mut store = molten_vcs_shell::AspenRepositoryStore::open(&store_dir).expect("open store");
    molten_vcs_shell::import_git_repo("OnixResearch/protected", &git_repo, &mut store).expect("initial import");

    let mut policy = molten_vcs_core::ProtectedBranchPolicy::default();
    policy.protected_path_prefixes.insert("cairn-policy".to_string());
    store
        .apply_command(molten_vcs_core::RepositoryCommand::SetPolicy { policy })
        .expect("set protected policy");

    std::fs::create_dir_all(git_repo.join("cairn-policy")).expect("mkdir cairn-policy");
    std::fs::write(git_repo.join("cairn-policy/rules.ncl"), b"{ allow = true }\n").expect("write policy");
    crate::support::git_in(&git_repo, &["add", "."]).expect("git add");
    crate::support::git_in(&git_repo, &["commit", "-m", "touch protected cairn policy"]).expect("git commit");

    let bundle_without_se = molten_vcs_core::ProofCarryingMergeBundle {
        cairn_receipt_blake3: molten_vcs_core::ContentDigest::of_bytes(b"cairn-r"),
        octet_receipt_blake3: molten_vcs_core::ContentDigest::of_bytes(b"octet-r"),
        valence_receipt_blake3: None,
        ucan_grant_digest: molten_vcs_core::ContentDigest::of_bytes(b"ucan-g"),
        se_approval_digest: None,
    };
    let err = molten_vcs_shell::import_git_repo_with_proof(
        "OnixResearch/protected",
        &git_repo,
        Some(bundle_without_se.clone()),
        &mut store,
    )
    .expect_err("protected path import without se_approval_digest must fail closed");
    assert!(matches!(
        err,
        molten_vcs_shell::RepositoryStoreError::State(molten_vcs_core::StateError::ProtectedPathApprovalMissing { .. })
    ));

    let mut bundle_with_se = bundle_without_se;
    bundle_with_se.se_approval_digest = Some(molten_vcs_core::ContentDigest::of_bytes(b"se-approval-1"));
    let receipt = molten_vcs_shell::import_git_repo_with_proof(
        "OnixResearch/protected",
        &git_repo,
        Some(bundle_with_se),
        &mut store,
    )
    .expect("protected path import with se_approval_digest succeeds");
    assert_eq!(receipt.refs_imported, 1);
}

#[cfg(unix)]
#[test]
fn sync_jj_repo_rejects_symlinked_dot_jj_and_op_store_escape() {
    let tmp = tempfile::TempDir::new().expect("tempdir");
    let outside = tmp.path().join("outside-secret");
    std::fs::create_dir_all(&outside).expect("mkdir outside");
    std::fs::write(outside.join("secret.txt"), b"TOP_SECRET").expect("write secret");

    let store_dir = tmp.path().join("store");
    let mut store = molten_vcs_shell::AspenRepositoryStore::open(&store_dir).expect("open store");

    let repo_1 = tmp.path().join("repo-sym-dot-jj");
    std::fs::create_dir_all(&repo_1).expect("mkdir repo1");
    std::os::unix::fs::symlink(&outside, repo_1.join(".jj")).expect("symlink .jj");
    let err1 = molten_vcs_shell::sync_jj_repo(
        &molten_vcs_shell::JjSyncRequest {
            repo_name: "OnixResearch/jj-esc1",
            repo_dir: &repo_1,
            origin_node: "node-a",
            timestamp_epoch: 1_700_000_000,
        },
        &mut store,
    )
    .expect_err("symlinked .jj must fail closed");
    assert!(matches!(err1, molten_vcs_shell::RepositoryStoreError::SymlinkRejected { .. }));

    let repo_2 = tmp.path().join("repo-sym-op-store");
    std::fs::create_dir_all(repo_2.join(".jj/repo")).expect("mkdir repo2");
    std::os::unix::fs::symlink(&outside, repo_2.join(".jj/repo/op_store")).expect("symlink op_store");
    let err2 = molten_vcs_shell::sync_jj_repo(
        &molten_vcs_shell::JjSyncRequest {
            repo_name: "OnixResearch/jj-esc2",
            repo_dir: &repo_2,
            origin_node: "node-a",
            timestamp_epoch: 1_700_000_001,
        },
        &mut store,
    )
    .expect_err("symlinked .jj/repo/op_store must fail closed");
    assert!(matches!(err2, molten_vcs_shell::RepositoryStoreError::SymlinkRejected { .. }));
}

#[test]
fn tampered_workspace_manifest_fails_closed_without_writing_cas_blobs() {
    let tmp = tempfile::TempDir::new().expect("tempdir");
    let git_repo = tmp.path().join("repo");
    std::fs::create_dir_all(&git_repo).expect("mkdir repo");
    crate::support::create_sample_git_repo(&git_repo).expect("create sample git repo");

    let store_dir = tmp.path().join("store");
    let mut store = molten_vcs_shell::AspenRepositoryStore::open(&store_dir).expect("open store");
    molten_vcs_shell::import_git_repo("OnixResearch/sample", &git_repo, &mut store).expect("import git");

    let ws_dir = tmp.path().join("ws-tamper");
    let manifest = molten_vcs_shell::create_workspace_with_id(
        "ws-tamper",
        &molten_vcs_shell::LeaseProvisionRequest {
            repo_name: "OnixResearch/sample",
            ref_name: "refs/heads/main",
            agent_id: "agent-1",
            now_tick: 100,
            lease_ttl_ticks: 60,
            dir: &ws_dir,
        },
        &mut store,
    )
    .expect("create workspace");

    let secret_payload = b"MUST_NOT_BE_WRITTEN_TO_CAS_ON_TAMPER";
    let secret_digest = molten_vcs_core::ContentDigest::of_bytes(secret_payload);
    std::fs::write(ws_dir.join("tampered.txt"), secret_payload).expect("write modified file");

    let manifest_path = ws_dir.join(molten_vcs_shell::WORKSPACE_MANIFEST_FILENAME);
    let mut bad_repo_manifest: molten_vcs_shell::WorkspaceManifest = manifest.clone();
    bad_repo_manifest.repo = "OnixResearch/other-repo".to_string();
    std::fs::write(&manifest_path, serde_json::to_vec_pretty(&bad_repo_manifest).expect("encode bad repo"))
        .expect("write bad repo manifest");

    let err_repo = molten_vcs_shell::flush_workspace(
        &molten_vcs_shell::FlushWorkspaceRequest {
            workspace_id: "ws-tamper",
            workspace_dir: &ws_dir,
            commit_msg: "tampered repo",
            now_tick: 110,
        },
        &mut store,
    )
    .expect_err("tampered manifest repo must fail closed");
    assert!(matches!(err_repo, molten_vcs_shell::RepositoryStoreError::InvalidData { .. }));
    assert!(matches!(
        store.get_blob(&secret_digest),
        Err(molten_vcs_shell::RepositoryStoreError::ObjectNotFound { .. })
    ));

    let mut bad_commit_manifest = manifest;
    bad_commit_manifest.base_commit = molten_vcs_core::ContentDigest::of_bytes(b"forged-base-commit");
    std::fs::write(&manifest_path, serde_json::to_vec_pretty(&bad_commit_manifest).expect("encode bad commit"))
        .expect("write bad commit manifest");

    let err_commit = molten_vcs_shell::flush_workspace(
        &molten_vcs_shell::FlushWorkspaceRequest {
            workspace_id: "ws-tamper",
            workspace_dir: &ws_dir,
            commit_msg: "tampered commit",
            now_tick: 115,
        },
        &mut store,
    )
    .expect_err("tampered manifest base_commit must fail closed");
    assert!(matches!(err_commit, molten_vcs_shell::RepositoryStoreError::InvalidData { .. }));
    assert!(matches!(
        store.get_blob(&secret_digest),
        Err(molten_vcs_shell::RepositoryStoreError::ObjectNotFound { .. })
    ));
}
