use std::path::Path;
use std::process::Command;

use super::TestResult;
use super::fail;
use super::path_str;

pub fn run_promote_output(
    root: &Path,
    request_path: &Path,
    authority_path: &Path,
    closure_path: &Path,
    signer_hex: &str,
) -> TestResult<std::process::Output> {
    Command::new(env!("CARGO_BIN_EXE_molten"))
        .args([
            "world-promotion",
            "promote",
            "--state-root",
            path_str(root)?,
            "--request",
            path_str(request_path)?,
            "--authority",
            path_str(authority_path)?,
            "--closure",
            path_str(closure_path)?,
            "--trusted-signer",
            signer_hex,
        ])
        .output()
        .map_err(|err| fail("command", err))
}

pub fn run_promote(
    root: &Path,
    request_path: &Path,
    authority_path: &Path,
    closure_path: &Path,
    signer_hex: &str,
) -> TestResult<String> {
    let output = run_promote_output(root, request_path, authority_path, closure_path, signer_hex)?;
    assert!(
        output.status.success(),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// Runs one `molten world-promotion` subcommand.
pub fn run_output(arguments: &[&str]) -> TestResult<std::process::Output> {
    Command::new(env!("CARGO_BIN_EXE_molten"))
        .arg("world-promotion")
        .args(arguments)
        .output()
        .map_err(|err| fail("command", err))
}

/// Runs one `molten world-promotion` subcommand that must succeed and returns stdout.
pub fn run_success(arguments: &[&str]) -> TestResult<String> {
    let output = run_output(arguments)?;
    assert!(
        output.status.success(),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).map_err(|err| fail("utf-8 stdout", err))
}
