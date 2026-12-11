use crate::test_support;

pub(crate) type CliResult<T> = std::result::Result<T, Box<dyn std::error::Error>>;

pub(crate) fn test_ref(label: &str) -> CliResult<String> {
    Ok(molten::codec::canonical_hash(&molten::codec::record("cli-test-ref", vec![molten::codec::string(
        label,
    )]))?)
}

pub(crate) fn molten_cmd() -> std::process::Command {
    let mut command = std::process::Command::new(env!("CARGO_BIN_EXE_molten"));
    command.current_dir(manifest_dir());
    command
}

/// The variable naming the independently provisioned source trust; each signed test captures it.
pub(crate) const SOURCE_TRUST_ENV: &str = "MOLTEN_TEST_SOURCE_TRUST";

pub(crate) fn source_gated_node_command(
    source_trust: Option<&std::ffi::OsStr>,
    root: &std::path::Path,
) -> CliResult<std::process::Command> {
    signed_molten_command(source_trust, &[root])
}

/// Every root that performs startup admission receives the same independently selected trust.
pub(crate) fn signed_molten_command(
    source_trust: Option<&std::ffi::OsStr>,
    roots: &[&std::path::Path],
) -> CliResult<std::process::Command> {
    let selected = source_trust.ok_or_else(|| {
        std::io::Error::other("real startup tests require independently provisioned MOLTEN_TEST_SOURCE_TRUST")
    })?;
    let bytes = std::fs::read(selected)?;
    let trust: serde_json::Value = serde_json::from_slice(&bytes)?;
    let output = trust
        .get("output")
        .and_then(serde_json::Value::as_str)
        .ok_or_else(|| std::io::Error::other("real source trust has no producer output"))?;
    for root in roots {
        std::fs::write(root.join("source-gate-trust.json"), &bytes)?;
    }
    let mut command = std::process::Command::new(std::path::Path::new(output).join("bin/molten"));
    command.current_dir(manifest_dir());
    Ok(command)
}

pub(crate) fn manifest_dir() -> std::path::PathBuf {
    let manifest_root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    manifest_root.parent().and_then(std::path::Path::parent).unwrap_or(manifest_root).to_path_buf()
}

pub(crate) fn temp_dir(label: &str) -> CliResult<test_support::ProcessWorkspace> {
    Ok(test_support::process_workspace(label)?)
}

pub(crate) fn read_preserves(path: &std::path::Path) -> CliResult<preserves::IOValue> {
    Ok(molten::codec::parse_text(&std::fs::read_to_string(path)?)?)
}

pub(crate) fn assert_success(output: &std::process::Output, label: &str) {
    assert!(
        output.status.success(),
        "{label} failed\nstatus: {}\nstdout:\n{}\nstderr:\n{}",
        output.status,
        stdout(output),
        stderr(output)
    );
}

pub(crate) fn assert_failure(output: &std::process::Output, label: &str) {
    assert!(
        !output.status.success(),
        "{label} unexpectedly succeeded\nstdout:\n{}\nstderr:\n{}",
        stdout(output),
        stderr(output)
    );
}

pub(crate) fn stdout(output: &std::process::Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

pub(crate) fn stderr(output: &std::process::Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

pub(crate) fn test_error(message: impl Into<String>) -> Box<dyn std::error::Error> {
    Box::new(std::io::Error::other(message.into()))
}
