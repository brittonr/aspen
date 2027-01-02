pub fn git_in(dir: &std::path::Path, args: &[&str]) -> Result<String, Box<dyn std::error::Error>> {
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

pub fn create_sample_git_repo(dir: &std::path::Path) -> Result<(String, String), Box<dyn std::error::Error>> {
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

    git_in(dir, &["tag", "-a", "v0.1.0", "-m", "release v0.1.0"])?;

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

    debug_assert_ne!(first_oid, head_oid);
    debug_assert!(!cob_oid.is_empty());
    Ok((first_oid, head_oid))
}

pub fn provision_sample_workspace(
    dir: &std::path::Path,
    now_tick: u64,
    store: &mut molten_vcs_shell::AspenRepositoryStore,
) -> Result<molten_vcs_shell::WorkspaceManifest, molten_vcs_shell::RepositoryStoreError> {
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

pub fn parse_and_exec_cli(argv: &[&str]) -> Result<serde_json::Value, Box<dyn std::error::Error>> {
    let args = <molten_vcs_shell::cli::RootArgs as clap::Parser>::try_parse_from(argv)?;
    Ok(molten_vcs_shell::cli::execute_args(args)?)
}
