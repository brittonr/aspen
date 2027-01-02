#[test]
fn git_import_export_and_corrupted_cas_blob_fails_closed() {
    let tmp = tempfile::TempDir::new().expect("tempdir");
    let git_repo = tmp.path().join("repo");
    std::fs::create_dir_all(&git_repo).expect("mkdir repo");
    let (_first_oid, head_oid) = crate::support::create_sample_git_repo(&git_repo).expect("create sample git repo");

    let store_dir = tmp.path().join("aspen-store");
    let mut store = molten_vcs_shell::AspenRepositoryStore::open(&store_dir).expect("open store");
    let receipt = molten_vcs_shell::import_git_repo("OnixResearch/sample", &git_repo, &mut store).expect("import git");

    assert_eq!(receipt.repo, "OnixResearch/sample");
    assert_eq!(receipt.commits_imported, 2);
    assert_eq!(receipt.blobs_imported, 4);
    assert_eq!(receipt.refs_imported, 2);
    assert_eq!(receipt.cobs_imported, 1);

    let aspen_head = store
        .lookup_aspen_by_git(molten_vcs_shell::GitOidKey {
            repo: "OnixResearch/sample",
            git_oid: &head_oid,
        })
        .expect("lookup aspen")
        .expect("head mapped");
    assert_eq!(store.lookup_git_by_aspen("OnixResearch/sample", &aspen_head).expect("lookup git"), Some(head_oid));

    let cob = store
        .read_indexed_cob(molten_vcs_core::CobKey {
            repo: "OnixResearch/sample",
            cob_type: "cairn.change",
            object_id: "chg-001",
        })
        .expect("read cob")
        .expect("cob present");
    assert_eq!(cob.epoch, 1);
    assert_eq!(cob.actor_id, "z6MkCreatorNode");

    let main_ref = molten_vcs_core::RefKey {
        repo: "OnixResearch/sample",
        ref_name: "refs/heads/main",
    };
    let export_ok = tmp.path().join("export-ok");
    let exp_receipt = molten_vcs_shell::export_git_ref(main_ref, &export_ok, &store).expect("export valid tree");
    assert_eq!(exp_receipt.files_exported, 3);
    for rel in ["README.md", "src/lib.rs", "src/extra.txt"] {
        assert_eq!(
            std::fs::read(export_ok.join(rel)).expect("read exported"),
            std::fs::read(git_repo.join(rel)).expect("read orig")
        );
    }

    let extra_digest = molten_vcs_core::ContentDigest::of_bytes(b"hello aspen cas\n");
    let blob_path = store.blob_path(&extra_digest);
    let orig_bytes = std::fs::read(&blob_path).expect("read original cas blob");
    std::fs::write(&blob_path, b"TAMPERED CORRUPT DATA").expect("corrupt blob on disk");

    let export_bad = tmp.path().join("export-bad");
    let err = molten_vcs_shell::export_git_ref(main_ref, &export_bad, &store)
        .expect_err("corrupted CAS blob must fail closed");
    assert!(matches!(err, molten_vcs_shell::RepositoryStoreError::IntegrityMismatch {
        object_kind: "blob",
        ..
    }));

    std::fs::write(&blob_path, orig_bytes).expect("restore blob");
    let expected_digest = store.state().state_digest();
    drop(store);
    let reopened = molten_vcs_shell::AspenRepositoryStore::open(&store_dir).expect("reopen store");
    assert_eq!(reopened.state().state_digest(), expected_digest);
    assert!(reopened.read_indexed_ref(main_ref).expect("read ref").is_some());
}

#[test]
fn cow_workspace_create_edit_flush_and_expired_or_stale_fence_fails_closed() {
    let tmp = tempfile::TempDir::new().expect("tempdir");
    let git_repo = tmp.path().join("repo");
    std::fs::create_dir_all(&git_repo).expect("mkdir repo");
    crate::support::create_sample_git_repo(&git_repo).expect("create sample git repo");

    let store_dir = tmp.path().join("aspen-store");
    let mut store = molten_vcs_shell::AspenRepositoryStore::open(&store_dir).expect("open store");
    molten_vcs_shell::import_git_repo("OnixResearch/sample", &git_repo, &mut store).expect("import git");

    let ws_dir = tmp.path().join("ws-agent-1");
    let manifest = crate::support::provision_sample_workspace(&ws_dir, 1_000, &mut store).expect("create workspace");
    assert_eq!(manifest.fence_token, 1);
    assert_eq!(std::fs::read_to_string(ws_dir.join("README.md")).expect("read ws readme"), "# Aspen VCS\n");

    std::fs::write(ws_dir.join("README.md"), b"# Aspen VCS v2\n").expect("edit readme");
    std::fs::write(ws_dir.join("src/added.rs"), b"pub const ADDED: bool = true;\n").expect("add file");
    std::fs::remove_file(ws_dir.join("src/extra.txt")).expect("delete extra");

    let flush = molten_vcs_shell::flush_workspace(
        &molten_vcs_shell::FlushWorkspaceRequest {
            workspace_id: "ws-1",
            workspace_dir: &ws_dir,
            commit_msg: "agent overlay edit",
            now_tick: 1_020,
        },
        &mut store,
    )
    .expect("flush workspace");
    assert_eq!(flush.upserts_count, 2);
    assert_eq!(flush.deletes_count, 1);

    let verify_dir = tmp.path().join("verify-flushed");
    molten_vcs_shell::export_commit_tree(
        molten_vcs_core::RefKey {
            repo: "OnixResearch/sample",
            ref_name: "refs/heads/main",
        },
        &flush.new_commit,
        &verify_dir,
        &store,
    )
    .expect("export flushed commit");
    assert_eq!(std::fs::read_to_string(verify_dir.join("README.md")).expect("read v2 readme"), "# Aspen VCS v2\n");
    assert_eq!(
        std::fs::read_to_string(verify_dir.join("src/added.rs")).expect("read added"),
        "pub const ADDED: bool = true;\n"
    );
    assert!(!verify_dir.join("src/extra.txt").exists());

    let expired_err = molten_vcs_shell::flush_workspace(
        &molten_vcs_shell::FlushWorkspaceRequest {
            workspace_id: "ws-1",
            workspace_dir: &ws_dir,
            commit_msg: "late flush",
            now_tick: 1_060,
        },
        &mut store,
    )
    .expect_err("expired lease flush must fail closed");
    assert!(matches!(
        expired_err,
        molten_vcs_shell::RepositoryStoreError::State(molten_vcs_core::StateError::WorkspaceLeaseExpired { .. })
    ));

    let reaped = molten_vcs_shell::reap_workspaces(1_065, &mut store).expect("reap");
    assert_eq!(reaped.expired_workspace_ids, vec!["ws-1".to_string()]);

    let ws_dir_2 = tmp.path().join("ws-agent-2");
    let manifest_2 =
        crate::support::provision_sample_workspace(&ws_dir_2, 1_070, &mut store).expect("reacquire workspace");
    assert_eq!(manifest_2.fence_token, 2);

    let stale_err = molten_vcs_shell::flush_workspace(
        &molten_vcs_shell::FlushWorkspaceRequest {
            workspace_id: "ws-1",
            workspace_dir: &ws_dir,
            commit_msg: "stale agent flush",
            now_tick: 1_080,
        },
        &mut store,
    )
    .expect_err("stale fence must fail closed");
    assert!(matches!(
        stale_err,
        molten_vcs_shell::RepositoryStoreError::State(molten_vcs_core::StateError::StaleFenceToken {
            expected: 2,
            actual: 1,
            ..
        })
    ));
}

#[test]
fn jj_sync_captures_op_store_and_materializes_working_copy() {
    let tmp = tempfile::TempDir::new().expect("tempdir");
    let repo_dir = tmp.path().join("jj-repo");
    std::fs::create_dir_all(repo_dir.join(".jj/repo/op_store/operations")).expect("mkdir op_store");
    std::fs::create_dir_all(repo_dir.join(".jj/repo/op_heads/heads")).expect("mkdir op_heads");
    std::fs::write(repo_dir.join(".jj/repo/op_store/operations/op0"), b"op-payload-0").expect("write op0");
    std::fs::write(repo_dir.join(".jj/repo/op_heads/heads/op0"), b"").expect("write head0");
    std::fs::write(repo_dir.join("notes.md"), b"synced via aspen jj bridge\n").expect("write notes");

    let store_dir = tmp.path().join("aspen-store");
    let mut store = molten_vcs_shell::AspenRepositoryStore::open(&store_dir).expect("open store");
    let sync = molten_vcs_shell::sync_jj_repo(
        &molten_vcs_shell::JjSyncRequest {
            repo_name: "OnixResearch/jj-demo",
            repo_dir: &repo_dir,
            origin_node: "britton-desktop",
            timestamp_epoch: 1_700_000_100,
        },
        &mut store,
    )
    .expect("jj sync");
    assert_eq!(sync.op_store_blobs_captured, 2);
    assert_eq!(sync.working_copy_files_captured, 1);
    assert_eq!(sync.op_heads.len(), 1);
    assert!(store.read_indexed_jj_op("OnixResearch/jj-demo", &sync.op_id).expect("read jj op").is_some());

    let remote_host_dir = tmp.path().join("aspen1-checkout");
    let exp = molten_vcs_shell::materialize_jj_op("OnixResearch/jj-demo", &sync.op_id, &remote_host_dir, &store)
        .expect("materialize jj op");
    assert_eq!(exp.files_exported, 1);
    assert_eq!(
        std::fs::read_to_string(remote_host_dir.join("notes.md")).expect("read remote notes"),
        "synced via aspen jj bridge\n"
    );
}
