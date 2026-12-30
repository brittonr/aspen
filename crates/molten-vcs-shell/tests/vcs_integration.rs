#![forbid(unsafe_code)]

fn git_in(dir: &std::path::Path, args: &[&str]) -> Result<String, Box<dyn std::error::Error>> {
    let out = std::process::Command::new("git")
        .current_dir(dir)
        .env("GIT_AUTHOR_NAME", "Aspen Test")
        .env("GIT_AUTHOR_EMAIL", "test@onix.dev")
        .env("GIT_COMMITTER_NAME", "Aspen Test")
        .env("GIT_COMMITTER_EMAIL", "test@onix.dev")
        .env("GIT_TERMINAL_PROMPT", "0")
        .args(args)
        .output()?;
    assert!(out.status.success(), "git {args:?} failed: {}", String::from_utf8_lossy(&out.stderr));
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

fn create_sample_git_repo(dir: &std::path::Path) -> Result<(String, String), Box<dyn std::error::Error>> {
    git_in(dir, &["init", "-b", "main"])?;
    std::fs::create_dir_all(dir.join("src"))?;
    std::fs::write(dir.join("README.md"), b"# Aspen VCS\n")?;
    std::fs::write(dir.join("src/lib.rs"), b"pub fn answer() -> u64 { 42 }\n")?;
    git_in(dir, &["add", "."])?;
    git_in(dir, &["commit", "-m", "initial commit"])?;
    let first_oid = git_in(dir, &["rev-parse", "HEAD"])?;

    std::fs::write(dir.join("src/extra.txt"), b"hello aspen cas\n")?;
    git_in(dir, &["add", "."])?;
    git_in(dir, &["commit", "-m", "add extra file"])?;
    let head_oid = git_in(dir, &["rev-parse", "HEAD"])?;

    // Add an annotated tag.
    git_in(dir, &["tag", "-a", "v0.1.0", "-m", "release v0.1.0"])?;

    // Add a Radicle COB ref under `refs/namespaces/<nid>/refs/cobs/<type>/<id>`.
    let cob_json = r#"{"title":"Migrate to Aspen VCS","state":"open"}"#;
    let cob_blob_path = dir.join(".tmp-cob.json");
    std::fs::write(&cob_blob_path, cob_json.as_bytes())?;
    let cob_oid = git_in(dir, &["hash-object", "-w", ".tmp-cob.json"])?;
    std::fs::remove_file(&cob_blob_path)?;
    git_in(dir, &[
        "update-ref",
        "refs/namespaces/z6MkCreatorNode/refs/cobs/cairn.change/chg-001",
        &cob_oid,
    ])?;

    Ok((first_oid, head_oid))
}

#[test]
fn git_roundtrip_import_export_and_corrupted_cas_blob_fails_closed() {
    let tmp = tempfile::TempDir::new().expect("tempdir");
    let git_repo = tmp.path().join("repo");
    std::fs::create_dir_all(&git_repo).expect("mkdir repo");
    let (_first_oid, head_oid) = create_sample_git_repo(&git_repo).expect("create sample git repo");

    let store_dir = tmp.path().join("aspen-store");
    let mut store = molten_vcs_shell::AspenVcsStore::open(&store_dir).expect("open store");
    let receipt = molten_vcs_shell::import_git_repo("OnixResearch/sample", &git_repo, &mut store).expect("import git");

    assert_eq!(receipt.repo, "OnixResearch/sample");
    assert_eq!(receipt.commits_imported, 2);
    assert_eq!(receipt.blobs_imported, 4); // README.md, src/lib.rs, src/extra.txt, COB blob
    assert_eq!(receipt.refs_imported, 2); // refs/heads/main, refs/tags/v0.1.0
    assert_eq!(receipt.cobs_imported, 1);

    // Bidirectional Git-OID <-> Aspen-VcsDigest mapping persisted in Redb.
    let aspen_head = store
        .lookup_aspen_by_git("OnixResearch/sample", &head_oid)
        .expect("lookup aspen")
        .expect("head mapped");
    assert_eq!(store.lookup_git_by_aspen("OnixResearch/sample", &aspen_head).expect("lookup git"), Some(head_oid));

    // Radicle COB persisted in both state machine and Redb secondary index.
    let cob = store
        .read_indexed_cob("OnixResearch/sample", "cairn.change", "chg-001")
        .expect("read cob")
        .expect("cob present");
    assert_eq!(cob.epoch, 1);
    assert_eq!(cob.actor_id, "z6MkCreatorNode");

    // Valid export matches original files byte-for-byte.
    let export_ok = tmp.path().join("export-ok");
    let exp_receipt = molten_vcs_shell::export_git_ref("OnixResearch/sample", "refs/heads/main", &export_ok, &store)
        .expect("export valid tree");
    assert_eq!(exp_receipt.files_exported, 3);
    assert_eq!(
        std::fs::read(export_ok.join("README.md")).expect("read exported readme"),
        std::fs::read(git_repo.join("README.md")).expect("read orig readme")
    );
    assert_eq!(
        std::fs::read(export_ok.join("src/lib.rs")).expect("read exported lib"),
        std::fs::read(git_repo.join("src/lib.rs")).expect("read orig lib")
    );
    assert_eq!(
        std::fs::read(export_ok.join("src/extra.txt")).expect("read exported extra"),
        std::fs::read(git_repo.join("src/extra.txt")).expect("read orig extra")
    );

    // Corrupt a CAS blob on disk and verify `export_git_ref` FAILS CLOSED with IntegrityMismatch!
    let extra_digest = molten_vcs_core::VcsDigest::of_bytes(b"hello aspen cas\n");
    let blob_path = store.blob_path(&extra_digest);
    let orig_bytes = std::fs::read(&blob_path).expect("read original cas blob");
    std::fs::write(&blob_path, b"TAMPERED CORRUPT DATA").expect("corrupt blob on disk");

    let export_bad = tmp.path().join("export-bad");
    let err = molten_vcs_shell::export_git_ref("OnixResearch/sample", "refs/heads/main", &export_bad, &store)
        .expect_err("corrupted CAS blob must fail closed");
    assert!(
        matches!(err, molten_vcs_shell::VcsStoreError::IntegrityMismatch {
            object_kind: "blob",
            ..
        }),
        "unexpected error: {err:?}"
    );

    // Restore blob and verify reopening store from disk recovers identical state_digest.
    std::fs::write(&blob_path, orig_bytes).expect("restore blob");
    let expected_digest = store.state().state_digest();
    drop(store);
    let reopened = molten_vcs_shell::AspenVcsStore::open(&store_dir).expect("reopen store");
    assert_eq!(reopened.state().state_digest(), expected_digest);
    assert!(reopened.read_indexed_ref("OnixResearch/sample", "refs/heads/main").expect("read ref").is_some());
}

fn provision_sample_workspace(
    dir: &std::path::Path,
    now_tick: u64,
    store: &mut molten_vcs_shell::AspenVcsStore,
) -> Result<molten_vcs_shell::WorkspaceManifest, molten_vcs_shell::VcsStoreError> {
    molten_vcs_shell::create_workspace_with_id(
        "ws-1",
        &molten_vcs_shell::LeaseProvisionRequest {
            repo_name: "OnixResearch/sample",
            ref_name: "refs/heads/main",
            agent_id: "worker-av1",
            now_tick,
            lease_ttl_ticks: 60,
            dir,
        },
        store,
    )
}

#[test]
fn cow_workspace_create_edit_flush_and_expired_or_stale_fence_fails_closed() {
    let tmp = tempfile::TempDir::new().expect("tempdir");
    let git_repo = tmp.path().join("repo");
    std::fs::create_dir_all(&git_repo).expect("mkdir repo");
    create_sample_git_repo(&git_repo).expect("create sample git repo");

    let store_dir = tmp.path().join("aspen-store");
    let mut store = molten_vcs_shell::AspenVcsStore::open(&store_dir).expect("open store");
    molten_vcs_shell::import_git_repo("OnixResearch/sample", &git_repo, &mut store).expect("import git");

    // Materialize CoW agent workspace.
    let ws_dir = tmp.path().join("ws-agent-1");
    let manifest = provision_sample_workspace(&ws_dir, 1_000, &mut store).expect("create workspace");
    assert_eq!(manifest.fence_token, 1);
    assert_eq!(std::fs::read_to_string(ws_dir.join("README.md")).expect("read ws readme"), "# Aspen VCS\n");

    // Edit one file, add a new file, and delete an existing file.
    std::fs::write(ws_dir.join("README.md"), b"# Aspen VCS v2\n").expect("edit readme");
    std::fs::write(ws_dir.join("src/added.rs"), b"pub const ADDED: bool = true;\n").expect("add file");
    std::fs::remove_file(ws_dir.join("src/extra.txt")).expect("delete extra");

    // Flush before expiry succeeds and produces a new commit.
    let flush = molten_vcs_shell::flush_workspace("ws-1", &ws_dir, "agent overlay edit", 1_020, &mut store)
        .expect("flush workspace");
    assert_eq!(flush.upserts_count, 2);
    assert_eq!(flush.deletes_count, 1);

    // Materialize the flushed commit to a fresh directory and verify exact tree contents.
    let verify_dir = tmp.path().join("verify-flushed");
    molten_vcs_shell::export_commit_tree(
        "OnixResearch/sample",
        "refs/heads/main",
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

    // Flushing at or after lease expiration tick MUST fail closed!
    let expired_err = molten_vcs_shell::flush_workspace("ws-1", &ws_dir, "late flush", 1_060, &mut store)
        .expect_err("expired lease flush must fail closed");
    assert!(matches!(
        expired_err,
        molten_vcs_shell::VcsStoreError::State(molten_vcs_core::VcsStateError::WorkspaceLeaseExpired { .. })
    ));

    // Reap expired workspaces and re-acquire `ws-1` with a new monotonic fence token (2).
    let reaped = molten_vcs_shell::reap_workspaces(1_065, &mut store).expect("reap");
    assert_eq!(reaped.expired_workspace_ids, vec!["ws-1".to_string()]);

    let ws_dir_2 = tmp.path().join("ws-agent-2");
    let manifest_2 = provision_sample_workspace(&ws_dir_2, 1_070, &mut store).expect("reacquire workspace");
    assert_eq!(manifest_2.fence_token, 2);

    // Attempting to flush using the stale directory (carrying fence_token=1) MUST fail closed!
    let stale_err = molten_vcs_shell::flush_workspace("ws-1", &ws_dir, "stale agent flush", 1_080, &mut store)
        .expect_err("stale fence must fail closed");
    assert!(matches!(
        stale_err,
        molten_vcs_shell::VcsStoreError::State(molten_vcs_core::VcsStateError::StaleFenceToken {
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
    let mut store = molten_vcs_shell::AspenVcsStore::open(&store_dir).expect("open store");
    let sync =
        molten_vcs_shell::sync_jj_repo("OnixResearch/jj-demo", &repo_dir, "britton-desktop", 1_700_000_100, &mut store)
            .expect("jj sync");
    assert_eq!(sync.op_store_blobs_captured, 2);
    assert_eq!(sync.working_copy_files_captured, 1);
    assert_eq!(sync.op_heads.len(), 1);
    assert!(store.read_indexed_jj_op("OnixResearch/jj-demo", &sync.op_id).expect("read jj op").is_some());

    // Another host materializes the synced jj op directly from Aspen CAS.
    let remote_host_dir = tmp.path().join("aspen1-checkout");
    let exp = molten_vcs_shell::materialize_jj_op("OnixResearch/jj-demo", &sync.op_id, &remote_host_dir, &store)
        .expect("materialize jj op");
    assert_eq!(exp.files_exported, 1);
    assert_eq!(
        std::fs::read_to_string(remote_host_dir.join("notes.md")).expect("read remote notes"),
        "synced via aspen jj bridge\n"
    );
}

#[test]
fn cli_migrate_fleet_cob_advance_ref_and_status_end_to_end() {
    let tmp = tempfile::TempDir::new().expect("tempdir");
    let repo_a = tmp.path().join("repo-a");
    let repo_b = tmp.path().join("repo-b");
    std::fs::create_dir_all(&repo_a).expect("mkdir a");
    std::fs::create_dir_all(&repo_b).expect("mkdir b");
    create_sample_git_repo(&repo_a).expect("create sample repo a");
    create_sample_git_repo(&repo_b).expect("create sample repo b");

    let store_dir = tmp.path().join("cli-store");
    let store_str = store_dir.to_string_lossy().to_string();

    // 1. init
    let init_args = <molten_vcs_shell::cli::RootArgs as clap::Parser>::try_parse_from([
        "aspen-vcs",
        "--store-dir",
        &store_str,
        "init",
    ])
    .expect("parse init");
    let init_out = molten_vcs_shell::cli::execute_args(init_args).expect("exec init");
    assert_eq!(init_out["schema"], "aspen.vcs.status.v1");

    // 2. migrate-fleet across two repos
    let spec_a = format!("OnixResearch/a={}", repo_a.display());
    let spec_b = format!("OnixResearch/b={}", repo_b.display());
    let fleet_args = <molten_vcs_shell::cli::RootArgs as clap::Parser>::try_parse_from([
        "aspen-vcs",
        "--store-dir",
        &store_str,
        "migrate-fleet",
        "--spec",
        &spec_a,
        "--spec",
        &spec_b,
    ])
    .expect("parse migrate-fleet");
    let fleet_out = molten_vcs_shell::cli::execute_args(fleet_args).expect("exec migrate-fleet");
    assert_eq!(fleet_out["schema"], "aspen.vcs.fleet-migration-receipt.v1");
    assert_eq!(fleet_out["total_commits"], 4);
    assert_eq!(fleet_out["total_cobs"], 2);

    // 3. cob put & list
    let cob_put = <molten_vcs_shell::cli::RootArgs as clap::Parser>::try_parse_from([
        "aspen-vcs",
        "--store-dir",
        &store_str,
        "cob",
        "put",
        "--repo",
        "OnixResearch/a",
        "--cob-type",
        "valence.proof",
        "--object-id",
        "prf-1",
        "--actor-id",
        "verifier-1",
        "--expected-epoch",
        "0",
        "--payload-json",
        r#"{"verdict":"pass"}"#,
    ])
    .expect("parse cob put");
    molten_vcs_shell::cli::execute_args(cob_put).expect("exec cob put");

    let cob_list = <molten_vcs_shell::cli::RootArgs as clap::Parser>::try_parse_from([
        "aspen-vcs",
        "--store-dir",
        &store_str,
        "cob",
        "list",
        "--repo",
        "OnixResearch/a",
    ])
    .expect("parse cob list");
    let list_out = molten_vcs_shell::cli::execute_args(cob_list).expect("exec cob list");
    assert_eq!(list_out["cobs"].as_array().expect("cobs array").len(), 2);

    // 4. advance-ref on protected `refs/heads/molten` rejects missing proof & accepts valid proof.
    let new_commit = molten_vcs_core::VcsDigest::of_bytes(b"commit-for-molten").to_string();
    let bad_adv = <molten_vcs_shell::cli::RootArgs as clap::Parser>::try_parse_from([
        "aspen-vcs",
        "--store-dir",
        &store_str,
        "advance-ref",
        "--repo",
        "OnixResearch/a",
        "--ref",
        "refs/heads/molten",
        "--new-commit",
        &new_commit,
    ])
    .expect("parse bad advance-ref");
    assert!(molten_vcs_shell::cli::execute_args(bad_adv).is_err());

    let cairn = molten_vcs_core::VcsDigest::of_bytes(b"cairn-1").to_string();
    let octet = molten_vcs_core::VcsDigest::of_bytes(b"octet-1").to_string();
    let ucan = molten_vcs_core::VcsDigest::of_bytes(b"ucan-1").to_string();
    let good_adv = <molten_vcs_shell::cli::RootArgs as clap::Parser>::try_parse_from([
        "aspen-vcs",
        "--store-dir",
        &store_str,
        "advance-ref",
        "--repo",
        "OnixResearch/a",
        "--ref",
        "refs/heads/molten",
        "--new-commit",
        &new_commit,
        "--cairn-receipt",
        &cairn,
        "--octet-receipt",
        &octet,
        "--ucan-grant",
        &ucan,
    ])
    .expect("parse good advance-ref");
    molten_vcs_shell::cli::execute_args(good_adv).expect("exec good advance-ref");

    // 5. status
    let status_args = <molten_vcs_shell::cli::RootArgs as clap::Parser>::try_parse_from([
        "aspen-vcs",
        "--store-dir",
        &store_str,
        "status",
    ])
    .expect("parse status");
    let status_out = molten_vcs_shell::cli::execute_args(status_args).expect("exec status");
    assert_eq!(status_out["refs_count"], 5);
    assert_eq!(status_out["cobs_count"], 3);
}

#[test]
fn export_refuses_symlink_mode_tree_entries() {
    let tmp = tempfile::TempDir::new().expect("tempdir");
    let store = molten_vcs_shell::AspenVcsStore::open(tmp.path().join("store")).expect("open store");
    let blob = store.put_blob(b"/etc/passwd").expect("put symlink target blob");
    let sym_entry =
        molten_vcs_core::VcsTreeEntry::new("escape".to_string(), blob, molten_vcs_core::VcsFileMode::Symlink, 11)
            .expect("sym entry");
    let tree = molten_vcs_core::VcsTree::from_entries(vec![sym_entry]).expect("tree");
    let tree_digest = store.put_tree(&tree).expect("put tree");
    let commit = molten_vcs_core::VcsCommit::new(molten_vcs_core::VcsRevisionDraft {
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
    let err =
        molten_vcs_shell::export_commit_tree("OnixResearch/sample", "refs/heads/main", &commit_digest, &target, &store)
            .expect_err("symlink mode must be refused on materialization");
    assert!(matches!(err, molten_vcs_shell::VcsStoreError::SymlinkRejected { .. }));
}

#[test]
fn oversized_on_disk_cas_blob_is_rejected_with_payload_too_large() {
    let tmp = tempfile::TempDir::new().expect("tempdir");
    let store = molten_vcs_shell::AspenVcsStore::open(tmp.path().join("store")).expect("open store");
    let digest = molten_vcs_core::VcsDigest::of_bytes(b"oversized-target");
    let blob_path = store.blob_path(&digest);
    std::fs::create_dir_all(blob_path.parent().expect("shard parent")).expect("mkdir shard");

    // Sparse file slightly larger than MAX_BLOB_BYTES: tests metadata + bounded read guard without OOM.
    let file = std::fs::File::create(&blob_path).expect("create oversized blob");
    file.set_len((molten_vcs_shell::MAX_BLOB_BYTES as u64) + 4096).expect("set_len sparse");
    drop(file);

    let err = store.get_blob(&digest).expect_err("oversized CAS blob must fail closed");
    assert!(
        matches!(
            err,
            molten_vcs_shell::VcsStoreError::Model(molten_vcs_core::VcsModelError::PayloadTooLarge { max, .. }) if max == molten_vcs_shell::MAX_BLOB_BYTES
        ),
        "unexpected error: {err:?}"
    );
}

#[test]
fn status_on_uninitialized_dir_is_strictly_read_only_and_creates_nothing() {
    let tmp = tempfile::TempDir::new().expect("tempdir");
    let missing_dir = tmp.path().join("never-initialized-store");
    let missing_str = missing_dir.to_string_lossy().to_string();

    let args = <molten_vcs_shell::cli::RootArgs as clap::Parser>::try_parse_from([
        "aspen-vcs",
        "--store-dir",
        &missing_str,
        "status",
    ])
    .expect("parse status");
    assert!(molten_vcs_shell::cli::execute_args(args).is_err(), "status on uninitialized dir must fail closed");
    assert!(!missing_dir.exists(), "read-only status must NOT create store directory");
    assert!(!missing_dir.join("vcs.redb").exists(), "read-only status must NOT create vcs.redb");
}

#[test]
fn import_git_repo_computes_touched_paths_and_enforces_se_approval_on_protected_paths() {
    let tmp = tempfile::TempDir::new().expect("tempdir");
    let git_repo = tmp.path().join("repo");
    std::fs::create_dir_all(&git_repo).expect("mkdir repo");
    create_sample_git_repo(&git_repo).expect("create sample git repo");

    let store_dir = tmp.path().join("aspen-store");
    let mut store = molten_vcs_shell::AspenVcsStore::open(&store_dir).expect("open store");
    molten_vcs_shell::import_git_repo("OnixResearch/protected", &git_repo, &mut store).expect("initial import");

    // Protect `cairn-policy` paths on protected branches.
    let mut policy = molten_vcs_core::ProtectedBranchPolicy::default();
    policy.protected_path_prefixes.insert("cairn-policy".to_string());
    store
        .apply_command(molten_vcs_core::VcsCommand::SetPolicy { policy })
        .expect("set protected policy");

    // Commit a change touching `cairn-policy/rules.ncl` in Git.
    std::fs::create_dir_all(git_repo.join("cairn-policy")).expect("mkdir cairn-policy");
    std::fs::write(git_repo.join("cairn-policy/rules.ncl"), b"{ allow = true }\n").expect("write policy");
    git_in(&git_repo, &["add", "."]).expect("git add");
    git_in(&git_repo, &["commit", "-m", "touch protected cairn policy"]).expect("git commit");

    // Proof bundle WITHOUT se_approval_digest MUST fail closed!
    let bundle_without_se = molten_vcs_core::ProofCarryingMergeBundle {
        cairn_receipt_blake3: molten_vcs_core::VcsDigest::of_bytes(b"cairn-r"),
        octet_receipt_blake3: molten_vcs_core::VcsDigest::of_bytes(b"octet-r"),
        valence_receipt_blake3: None,
        ucan_grant_digest: molten_vcs_core::VcsDigest::of_bytes(b"ucan-g"),
        se_approval_digest: None,
    };
    let err = molten_vcs_shell::import_git_repo_with_proof(
        "OnixResearch/protected",
        &git_repo,
        Some(bundle_without_se.clone()),
        &mut store,
    )
    .expect_err("protected path import without se_approval_digest must fail closed");
    assert!(
        matches!(
            err,
            molten_vcs_shell::VcsStoreError::State(molten_vcs_core::VcsStateError::ProtectedPathApprovalMissing { .. })
        ),
        "unexpected error: {err:?}"
    );

    // Providing se_approval_digest succeeds cleanly!
    let mut bundle_with_se = bundle_without_se;
    bundle_with_se.se_approval_digest = Some(molten_vcs_core::VcsDigest::of_bytes(b"se-approval-1"));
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
    let mut store = molten_vcs_shell::AspenVcsStore::open(&store_dir).expect("open store");

    // Case 1: symlinked `.jj` directory pointing outside `repo_dir`.
    let repo_1 = tmp.path().join("repo-sym-dot-jj");
    std::fs::create_dir_all(&repo_1).expect("mkdir repo1");
    std::os::unix::fs::symlink(&outside, repo_1.join(".jj")).expect("symlink .jj");
    let err1 = molten_vcs_shell::sync_jj_repo("OnixResearch/jj-esc1", &repo_1, "node-a", 1_700_000_000, &mut store)
        .expect_err("symlinked .jj must fail closed");
    assert!(matches!(err1, molten_vcs_shell::VcsStoreError::SymlinkRejected { .. }));

    // Case 2: symlinked `.jj/repo/op_store` pointing outside `repo_dir`.
    let repo_2 = tmp.path().join("repo-sym-op-store");
    std::fs::create_dir_all(repo_2.join(".jj/repo")).expect("mkdir repo2");
    std::os::unix::fs::symlink(&outside, repo_2.join(".jj/repo/op_store")).expect("symlink op_store");
    let err2 = molten_vcs_shell::sync_jj_repo("OnixResearch/jj-esc2", &repo_2, "node-a", 1_700_000_001, &mut store)
        .expect_err("symlinked .jj/repo/op_store must fail closed");
    assert!(matches!(err2, molten_vcs_shell::VcsStoreError::SymlinkRejected { .. }));
}

#[test]
fn tampered_workspace_manifest_fails_closed_without_writing_cas_blobs() {
    let tmp = tempfile::TempDir::new().expect("tempdir");
    let git_repo = tmp.path().join("repo");
    std::fs::create_dir_all(&git_repo).expect("mkdir repo");
    create_sample_git_repo(&git_repo).expect("create sample git repo");

    let store_dir = tmp.path().join("store");
    let mut store = molten_vcs_shell::AspenVcsStore::open(&store_dir).expect("open store");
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
    let secret_digest = molten_vcs_core::VcsDigest::of_bytes(secret_payload);
    std::fs::write(ws_dir.join("tampered.txt"), secret_payload).expect("write modified file");

    // Case 1: Tamper with `manifest.repo`.
    let manifest_path = ws_dir.join(molten_vcs_shell::WORKSPACE_MANIFEST_FILENAME);
    let mut bad_repo_manifest: molten_vcs_shell::WorkspaceManifest = manifest.clone();
    bad_repo_manifest.repo = "OnixResearch/other-repo".to_string();
    std::fs::write(&manifest_path, serde_json::to_vec_pretty(&bad_repo_manifest).expect("encode bad repo"))
        .expect("write bad repo manifest");

    let err_repo = molten_vcs_shell::flush_workspace("ws-tamper", &ws_dir, "tampered repo", 110, &mut store)
        .expect_err("tampered manifest repo must fail closed");
    assert!(matches!(err_repo, molten_vcs_shell::VcsStoreError::InvalidData { .. }));
    assert!(matches!(
        store.get_blob(&secret_digest),
        Err(molten_vcs_shell::VcsStoreError::ObjectNotFound { .. })
    ));

    // Case 2: Tamper with `manifest.base_commit`.
    let mut bad_commit_manifest = manifest;
    bad_commit_manifest.base_commit = molten_vcs_core::VcsDigest::of_bytes(b"forged-base-commit");
    std::fs::write(&manifest_path, serde_json::to_vec_pretty(&bad_commit_manifest).expect("encode bad commit"))
        .expect("write bad commit manifest");

    let err_commit = molten_vcs_shell::flush_workspace("ws-tamper", &ws_dir, "tampered commit", 115, &mut store)
        .expect_err("tampered manifest base_commit must fail closed");
    assert!(matches!(err_commit, molten_vcs_shell::VcsStoreError::InvalidData { .. }));
    assert!(matches!(
        store.get_blob(&secret_digest),
        Err(molten_vcs_shell::VcsStoreError::ObjectNotFound { .. })
    ));
}

#[test]
fn cli_clock_dependent_commands_reject_ambient_clock_and_accept_injected_clock() {
    let tmp = tempfile::TempDir::new().expect("tempdir");
    let store_dir = tmp.path().join("cli-clock-store");
    let store_str = store_dir.to_string_lossy().to_string();

    let init_args = <molten_vcs_shell::cli::RootArgs as clap::Parser>::try_parse_from([
        "aspen-vcs",
        "--store-dir",
        &store_str,
        "init",
    ])
    .expect("parse init");
    molten_vcs_shell::cli::execute_args(init_args).expect("exec init");

    // Omitting --now-tick without an injected clock MUST fail closed (no ambient wall clock).
    let reap_no_tick = <molten_vcs_shell::cli::RootArgs as clap::Parser>::try_parse_from([
        "aspen-vcs",
        "--store-dir",
        &store_str,
        "workspace",
        "reap",
    ])
    .expect("parse reap");
    let err = molten_vcs_shell::cli::execute_args(reap_no_tick).expect_err("omitting --now-tick must fail closed");
    assert!(matches!(err, molten_vcs_shell::VcsStoreError::InvalidData { .. }));

    // Providing an explicit injected clock succeeds deterministically.
    let reap_injected = <molten_vcs_shell::cli::RootArgs as clap::Parser>::try_parse_from([
        "aspen-vcs",
        "--store-dir",
        &store_str,
        "workspace",
        "reap",
    ])
    .expect("parse reap");
    let out = molten_vcs_shell::cli::execute_args_with_clock(reap_injected, Some(1_700_000_000))
        .expect("exec reap with injected clock");
    assert_eq!(out["now_tick"], 1_700_000_000);
}
