#![forbid(unsafe_code)]

//! End-to-end positive and negative CLI integration tests for the primary 10-noun `aspen` binary
//! and the preserved `molten` compatibility entrypoint.
// r[verify molten.operator_workflow.consolidated_cli_and_readonly_status]
// r[verify molten.operator_workflow.dev_cluster_and_embedded_nickel]

use std::os::unix::fs::PermissionsExt as _;

mod workflows;

pub(crate) fn aspen_bin() -> std::path::PathBuf {
    std::path::PathBuf::from(env!("CARGO_BIN_EXE_aspen"))
}

pub(crate) fn molten_bin() -> std::path::PathBuf {
    std::path::PathBuf::from(env!("CARGO_BIN_EXE_molten"))
}

fn repo_root() -> std::io::Result<std::path::PathBuf> {
    std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize()
}

pub(crate) fn fixture_bundle() -> std::io::Result<std::path::PathBuf> {
    Ok(repo_root()?.join("tests/fixtures/wasm-component-runtime/producer-tree-handoff/materialization-bundle.json"))
}

struct SubcommandPart<'a> {
    prefix: &'a str,
    name: &'a str,
}

fn child_subcommand_path(part: SubcommandPart<'_>) -> String {
    if part.prefix.is_empty() {
        String::from(part.name)
    } else {
        format!("{} {}", part.prefix, part.name)
    }
}

fn collect_subcommand_paths(command: &clap::Command) -> Vec<String> {
    const MAX_SUBCOMMAND_PATHS: usize = 512;
    let mut out = Vec::with_capacity(64);
    let mut stack: Vec<(&clap::Command, String)> = vec![(command, String::new())];
    while let Some((current, prefix)) = stack.pop() {
        if !prefix.is_empty() {
            assert!(out.len() < MAX_SUBCOMMAND_PATHS, "CLI subcommand count exceeded bound {MAX_SUBCOMMAND_PATHS}");
            out.push(prefix.clone());
        }
        let children: Vec<&clap::Command> = current.get_subcommands().filter(|sub| sub.get_name() != "help").collect();
        for sub in children.into_iter().rev() {
            let path = child_subcommand_path(SubcommandPart {
                prefix: &prefix,
                name: sub.get_name(),
            });
            stack.push((sub, path));
        }
    }
    assert!(stack.is_empty());
    out
}

// r[verify molten.operator_workflow.consolidated_cli_and_readonly_status]
#[test]
fn aspen_cli_has_ten_nouns_exposes_dev_build_and_zero_fixtures() {
    let command = molten_cli::aspen_command();
    let top_level: Vec<&str> =
        command.get_subcommands().map(clap::Command::get_name).filter(|name| *name != "help").collect();

    assert!(top_level.len() <= 10, "aspen CLI must have <= 10 top-level nouns, got: {top_level:?}");
    assert_eq!(top_level, molten_cli::ASPEN_TOP_LEVEL_NOUNS);

    let all_paths = collect_subcommand_paths(&command);
    assert!(all_paths.iter().any(|path| path == "dev build"), "aspen CLI must expose `aspen dev build`");
    assert!(
        all_paths.iter().any(|path| path == "node status"),
        "aspen CLI must expose read-only `aspen node status`"
    );

    for path in &all_paths {
        let lowered = path.to_ascii_lowercase();
        assert!(!lowered.contains("fixture"), "aspen primary CLI must not expose internal fixture command: `{path}`");
        assert!(!lowered.contains("harness"), "aspen primary CLI must not expose internal harness command: `{path}`");
        assert!(
            !lowered.contains("prod-soak"),
            "aspen primary CLI must not expose internal prod-soak command: `{path}`"
        );
    }

    let help = std::process::Command::new(aspen_bin()).arg("--help").output().expect("run aspen --help");
    assert!(help.status.success(), "aspen --help failed: {}", String::from_utf8_lossy(&help.stderr));
    let help_stdout = String::from_utf8_lossy(&help.stdout);
    for noun in molten_cli::ASPEN_TOP_LEVEL_NOUNS {
        assert!(help_stdout.contains(noun), "aspen --help missing noun `{noun}`");
    }

    let dev_build_help = std::process::Command::new(aspen_bin())
        .args(["dev", "build", "--help"])
        .output()
        .expect("run aspen dev build --help");
    assert!(
        dev_build_help.status.success(),
        "aspen dev build --help failed: {}",
        String::from_utf8_lossy(&dev_build_help.stderr)
    );
    assert!(String::from_utf8_lossy(&dev_build_help.stdout).contains("--bundle"));
}

// r[verify molten.operator_workflow.consolidated_cli_and_readonly_status]
#[test]
fn aspen_cli_rejects_removed_fixture_and_test_harness_commands() {
    for invalid_argv in [
        &["node", "provenance-fixture", "--help"][..],
        &["node", "iroh-router-fixture", "--help"][..],
        &["cluster", "harness-run", "--help"][..],
        &["test", "catalog", "list"][..],
        &["fabric-time", "run-fixture"][..],
    ] {
        let output = std::process::Command::new(aspen_bin())
            .args(invalid_argv)
            .output()
            .expect("invoke aspen with rejected command");
        assert!(!output.status.success(), "aspen must reject internal/fixture command `{invalid_argv:?}`");
        assert_eq!(
            output.status.code(),
            Some(2),
            "rejected command `{invalid_argv:?}` should fail Clap argument parsing with exit code 2"
        );
    }
}

// r[verify molten.operator_workflow.consolidated_cli_and_readonly_status]
#[test]
fn aspen_node_status_is_strictly_readonly_on_0555_state_root() {
    let dir = tempfile::tempdir().expect("tempdir");
    let state_root = dir.path().join("readonly-node-state");
    std::fs::create_dir_all(&state_root).expect("create state root");
    std::fs::write(state_root.join("node-config.preserves"), b"<node-config-v1>").expect("seed config");

    std::fs::set_permissions(&state_root, std::fs::Permissions::from_mode(0o555)).expect("chmod 0555");

    let output = std::process::Command::new(aspen_bin())
        .args(["node", "status", "--state-root"])
        .arg(&state_root)
        .arg("--json")
        .output()
        .expect("run aspen node status");

    std::fs::set_permissions(&state_root, std::fs::Permissions::from_mode(0o755))
        .expect("restore 0755 permissions on state root");

    assert!(
        output.status.success(),
        "aspen node status failed against 0555 state root: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let parsed: serde_json::Value = serde_json::from_slice(&output.stdout).expect("parse status json");
    assert_eq!(parsed["has_config"], serde_json::Value::Bool(true));
    assert_eq!(parsed["lifecycle"], serde_json::Value::String(String::from("initialized")));

    let entries: Vec<String> = std::fs::read_dir(&state_root)
        .expect("read state root")
        .map(|entry| entry.expect("dir entry").file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(entries, vec![String::from("node-config.preserves")]);

    let missing = std::process::Command::new(aspen_bin())
        .args(["node", "status", "--state-root"])
        .arg(dir.path().join("does-not-exist"))
        .output()
        .expect("run aspen node status on missing root");
    assert!(!missing.status.success(), "aspen node status must fail closed on missing state root");
}
