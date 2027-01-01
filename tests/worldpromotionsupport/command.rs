pub fn run_promote_output(
    root: &std::path::Path,
    request_path: &std::path::Path,
    authority_path: &std::path::Path,
    closure_path: &std::path::Path,
    signer_hex: &str,
) -> super::TestResult<std::process::Output> {
    std::process::Command::new(env!("CARGO_BIN_EXE_molten"))
        .args([
            "world-promotion",
            "promote",
            "--state-root",
            super::path_str(root)?,
            "--request",
            super::path_str(request_path)?,
            "--authority",
            super::path_str(authority_path)?,
            "--closure",
            super::path_str(closure_path)?,
            "--trusted-signer",
            signer_hex,
        ])
        .output()
        .map_err(|err| super::fail("command", err))
}

pub fn run_promote(
    root: &std::path::Path,
    request_path: &std::path::Path,
    authority_path: &std::path::Path,
    closure_path: &std::path::Path,
    signer_hex: &str,
) -> super::TestResult<String> {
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
pub fn run_output(arguments: &[&str]) -> super::TestResult<std::process::Output> {
    std::process::Command::new(env!("CARGO_BIN_EXE_molten"))
        .arg("world-promotion")
        .args(arguments)
        .output()
        .map_err(|err| super::fail("command", err))
}

/// Runs one `molten world-promotion` subcommand that must succeed and returns stdout.
pub fn run_success(arguments: &[&str]) -> super::TestResult<String> {
    let output = run_output(arguments)?;
    assert!(
        output.status.success(),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).map_err(|err| super::fail("utf-8 stdout", err))
}
