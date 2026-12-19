#![forbid(unsafe_code)]
//! Integration smoke tests for the standalone `aspen-vault` binary target.

fn run_aspen_vault(args: &[&str]) -> core::result::Result<std::process::Output, String> {
    std::process::Command::new(env!("CARGO_BIN_EXE_aspen-vault"))
        .args(args)
        .output()
        .map_err(|err| format!("failed to spawn aspen-vault binary: {err}"))
}

#[test]
fn aspen_vault_root_help_lists_subcommands() -> core::result::Result<(), String> {
    let output = run_aspen_vault(&["--help"])?;
    if !output.status.success() {
        return Err(format!("aspen-vault --help failed with status {}", output.status));
    }
    let stdout = std::str::from_utf8(&output.stdout).map_err(|err| format!("invalid utf-8 stdout: {err}"))?;
    assert!(stdout.contains("aspen-vault"), "expected binary name in help: {stdout}");
    assert!(stdout.contains("serve"), "expected serve subcommand in help: {stdout}");
    assert!(stdout.contains("split-kek"), "expected split-kek subcommand in help: {stdout}");
    assert!(stdout.contains("lease-issue"), "expected lease-issue subcommand in help: {stdout}");
    assert!(stdout.contains("rotate-due"), "expected rotate-due subcommand in help: {stdout}");
    Ok(())
}

#[test]
fn aspen_vault_split_kek_and_serve_help_expose_threshold_and_uki_flags() -> core::result::Result<(), String> {
    let split = run_aspen_vault(&["split-kek", "--help"])?;
    if !split.status.success() {
        return Err(format!("aspen-vault split-kek --help failed with status {}", split.status));
    }
    let split_stdout = std::str::from_utf8(&split.stdout).map_err(|err| format!("invalid utf-8 stdout: {err}"))?;
    assert!(split_stdout.contains("--kek-file"), "missing --kek-file in split-kek help");
    assert!(split_stdout.contains("--threshold"), "missing --threshold in split-kek help");
    assert!(split_stdout.contains("--shares"), "missing --shares in split-kek help");
    assert!(split_stdout.contains("--out-dir"), "missing --out-dir in split-kek help");

    let serve = run_aspen_vault(&["serve", "--help"])?;
    if !serve.status.success() {
        return Err(format!("aspen-vault serve --help failed with status {}", serve.status));
    }
    let serve_stdout = std::str::from_utf8(&serve.stdout).map_err(|err| format!("invalid utf-8 stdout: {err}"))?;
    assert!(serve_stdout.contains("--listen"), "missing --listen in serve help");
    assert!(serve_stdout.contains("--kek-file"), "missing --kek-file in serve help");
    assert!(serve_stdout.contains("--kek-shares"), "missing --kek-shares in serve help");
    assert!(serve_stdout.contains("--kek-peer-quorum"), "missing --kek-peer-quorum in serve help");
    assert!(serve_stdout.contains("--local-kek-share"), "missing --local-kek-share in serve help");
    assert!(serve_stdout.contains("--state-dir"), "missing --state-dir in serve help");
    assert!(serve_stdout.contains("--uki-policy"), "missing --uki-policy in serve help");
    Ok(())
}
