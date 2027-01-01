#[test]
fn cli_migrate_fleet_cob_advance_ref_and_status_end_to_end() {
    let tmp = tempfile::TempDir::new().expect("tempdir");
    let repo_a = tmp.path().join("repo-a");
    let repo_b = tmp.path().join("repo-b");
    std::fs::create_dir_all(&repo_a).expect("mkdir a");
    std::fs::create_dir_all(&repo_b).expect("mkdir b");
    crate::support::create_sample_git_repo(&repo_a).expect("create sample repo a");
    crate::support::create_sample_git_repo(&repo_b).expect("create sample repo b");

    let store_dir = tmp.path().join("cli-store");
    let store_str = store_dir.to_string_lossy().to_string();

    let init_out = crate::support::parse_and_exec_cli(&["aspen-vcs", "--store-dir", &store_str, "init"]).expect("init");
    assert_eq!(init_out["schema"], "aspen.vcs.status.v1");

    let spec_a = format!("OnixResearch/a={}", repo_a.display());
    let spec_b = format!("OnixResearch/b={}", repo_b.display());
    let fleet_out = crate::support::parse_and_exec_cli(&[
        "aspen-vcs",
        "--store-dir",
        &store_str,
        "migrate-fleet",
        "--spec",
        &spec_a,
        "--spec",
        &spec_b,
    ])
    .expect("migrate-fleet");
    assert_eq!(fleet_out["schema"], "aspen.vcs.fleet-migration-receipt.v1");
    assert_eq!(fleet_out["total_commits"], 4);
    assert_eq!(fleet_out["total_cobs"], 2);

    crate::support::parse_and_exec_cli(&[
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
    .expect("cob put");

    let list_out = crate::support::parse_and_exec_cli(&[
        "aspen-vcs",
        "--store-dir",
        &store_str,
        "cob",
        "list",
        "--repo",
        "OnixResearch/a",
    ])
    .expect("cob list");
    assert_eq!(list_out["cobs"].as_array().expect("cobs array").len(), 2);

    verify_protected_advance_and_status(&store_str).expect("advance-ref and status");
}

fn verify_protected_advance_and_status(store_str: &str) -> Result<(), Box<dyn std::error::Error>> {
    let new_commit = molten_vcs_core::ContentDigest::of_bytes(b"commit-for-molten").to_string();
    assert!(
        crate::support::parse_and_exec_cli(&[
            "aspen-vcs",
            "--store-dir",
            store_str,
            "advance-ref",
            "--repo",
            "OnixResearch/a",
            "--ref",
            "refs/heads/molten",
            "--new-commit",
            &new_commit,
        ])
        .is_err()
    );

    let cairn = molten_vcs_core::ContentDigest::of_bytes(b"cairn-1").to_string();
    let octet = molten_vcs_core::ContentDigest::of_bytes(b"octet-1").to_string();
    let ucan = molten_vcs_core::ContentDigest::of_bytes(b"ucan-1").to_string();
    crate::support::parse_and_exec_cli(&[
        "aspen-vcs",
        "--store-dir",
        store_str,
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
    ])?;

    let status_out = crate::support::parse_and_exec_cli(&["aspen-vcs", "--store-dir", store_str, "status"])?;
    assert_eq!(status_out["refs_count"], 5);
    assert_eq!(status_out["cobs_count"], 3);
    Ok(())
}

#[test]
fn status_on_uninitialized_dir_is_strictly_read_only_and_creates_nothing() {
    let tmp = tempfile::TempDir::new().expect("tempdir");
    let missing_dir = tmp.path().join("never-initialized-store");
    let missing_str = missing_dir.to_string_lossy().to_string();

    assert!(
        crate::support::parse_and_exec_cli(&["aspen-vcs", "--store-dir", &missing_str, "status"]).is_err(),
        "status on uninitialized dir must fail closed"
    );
    assert!(!missing_dir.exists(), "read-only status must NOT create store directory");
    assert!(!missing_dir.join("vcs.redb").exists(), "read-only status must NOT create vcs.redb");
}

#[test]
fn cli_clock_dependent_commands_reject_ambient_clock_and_accept_injected_clock() {
    let tmp = tempfile::TempDir::new().expect("tempdir");
    let store_dir = tmp.path().join("cli-clock-store");
    let store_str = store_dir.to_string_lossy().to_string();

    crate::support::parse_and_exec_cli(&["aspen-vcs", "--store-dir", &store_str, "init"]).expect("exec init");

    let err = crate::support::parse_and_exec_cli(&["aspen-vcs", "--store-dir", &store_str, "workspace", "reap"])
        .expect_err("omitting --now-tick must fail closed");
    assert!(err.to_string().contains("--now-tick"));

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
