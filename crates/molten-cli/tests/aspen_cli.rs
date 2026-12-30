#![forbid(unsafe_code)]

//! End-to-end positive and negative CLI integration tests for the primary 10-noun `aspen` binary
//! and the preserved `molten` compatibility entrypoint.
// r[verify molten.operator_workflow.consolidated_cli_and_readonly_status]
// r[verify molten.operator_workflow.dev_cluster_and_embedded_nickel]

use std::os::unix::fs::PermissionsExt as _;

fn aspen_bin() -> std::path::PathBuf {
    std::path::PathBuf::from(env!("CARGO_BIN_EXE_aspen"))
}

fn molten_bin() -> std::path::PathBuf {
    std::path::PathBuf::from(env!("CARGO_BIN_EXE_molten"))
}

fn repo_root() -> std::io::Result<std::path::PathBuf> {
    std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize()
}

fn fixture_bundle() -> std::io::Result<std::path::PathBuf> {
    Ok(repo_root()?.join("tests/fixtures/wasm-component-runtime/producer-tree-handoff/materialization-bundle.json"))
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
            let name = sub.get_name();
            let path = if prefix.is_empty() {
                String::from(name)
            } else {
                format!("{prefix} {name}")
            };
            stack.push((sub, path));
        }
    }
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

    // Verify compiled `aspen --help` and `aspen dev build --help` succeed cleanly.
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

    // Lock directory read-only (`0o555`) so any accidental write, lockfile, or receipt fails EACCES.
    std::fs::set_permissions(&state_root, std::fs::Permissions::from_mode(0o555)).expect("chmod 0555");

    let output = std::process::Command::new(aspen_bin())
        .args(["node", "status", "--state-root"])
        .arg(&state_root)
        .arg("--json")
        .output()
        .expect("run aspen node status");

    // Restore permissions before asserting so tempfile cleanup always succeeds.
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

    // Confirm zero extra files were written inside state_root.
    let entries: Vec<String> = std::fs::read_dir(&state_root)
        .expect("read state root")
        .map(|entry| entry.expect("dir entry").file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(entries, vec![String::from("node-config.preserves")]);

    // Negative test: missing state root fails closed with non-zero exit code.
    let missing = std::process::Command::new(aspen_bin())
        .args(["node", "status", "--state-root"])
        .arg(dir.path().join("does-not-exist"))
        .output()
        .expect("run aspen node status on missing root");
    assert!(!missing.status.success(), "aspen node status must fail closed on missing state root");
}

// r[verify molten.operator_workflow.dev_cluster_and_embedded_nickel]
#[test]
fn aspen_dev_build_up_deploy_down_and_negative_bind_verify_end_to_end() {
    let dir = tempfile::tempdir().expect("tempdir");
    let root = dir.path().join("dev-3node");
    let bundle = fixture_bundle().expect("canonical fixture bundle");

    // 1. `aspen dev build --bundle ... --json`
    let build = std::process::Command::new(aspen_bin())
        .args(["dev", "build", "--bundle"])
        .arg(&bundle)
        .arg("--json")
        .output()
        .expect("run aspen dev build");
    assert!(build.status.success(), "aspen dev build failed: {}", String::from_utf8_lossy(&build.stderr));
    let build_json: serde_json::Value = serde_json::from_slice(&build.stdout).expect("build receipt json");
    assert_eq!(build_json["schema"], "dev-mantle-build-receipt-v1");
    assert_eq!(build_json["cross_build_invoked"], false);

    // 2. Planted negative: `aspen dev up` rejects wildcard listener `0.0.0.0:9001` fail-closed.
    let bad_up = std::process::Command::new(aspen_bin())
        .args(["dev", "up", "--root"])
        .arg(dir.path().join("bad-dev"))
        .args(["--nodes", "1", "--listener", "0.0.0.0:9001"])
        .output()
        .expect("run bad aspen dev up");
    assert!(!bad_up.status.success(), "aspen dev up must reject non-loopback listener");

    // 3. `aspen dev up --nodes 3 --json` (<2s)
    let up = std::process::Command::new(aspen_bin())
        .args(["dev", "up", "--root"])
        .arg(&root)
        .args(["--nodes", "3", "--cluster-id", "aspen-cli-it", "--json"])
        .output()
        .expect("run aspen dev up");
    assert!(up.status.success(), "aspen dev up failed: {}", String::from_utf8_lossy(&up.stderr));
    let up_json: serde_json::Value = serde_json::from_slice(&up.stdout).expect("dev up receipt json");
    assert_eq!(up_json["schema"], "dev-ephemeral-startup-receipt-v1");
    assert_eq!(up_json["trust"], molten::delegation::isolation::DEV_RECEIPT_TRUST_LABEL);
    assert_eq!(up_json["nodes"].as_array().map(Vec::len), Some(3));
    assert!(
        up_json["startup_elapsed_ms"].as_u64().unwrap_or(u64::MAX) < 2_000,
        "aspen dev up exceeded 2s budget: {up_json}"
    );

    // 4. `aspen dev deploy --bundle ... --json`
    let deploy = std::process::Command::new(aspen_bin())
        .args(["dev", "deploy", "--root"])
        .arg(&root)
        .arg("--bundle")
        .arg(&bundle)
        .args(["--actor", "counter-it", "--json"])
        .output()
        .expect("run aspen dev deploy");
    assert!(deploy.status.success(), "aspen dev deploy failed: {}", String::from_utf8_lossy(&deploy.stderr));
    let deploy_json: serde_json::Value = serde_json::from_slice(&deploy.stdout).expect("deploy json");
    assert_eq!(deploy_json["schema"], "dev-ephemeral-deploy-receipt-v1");
    assert_eq!(deploy_json["target_nodes"].as_array().map(Vec::len), Some(3));

    // 5. `aspen dev down --json`
    let down = std::process::Command::new(aspen_bin())
        .args(["dev", "down", "--root"])
        .arg(&root)
        .arg("--json")
        .output()
        .expect("run aspen dev down");
    assert!(down.status.success(), "aspen dev down failed: {}", String::from_utf8_lossy(&down.stderr));
    let down_json: serde_json::Value = serde_json::from_slice(&down.stdout).expect("down json");
    assert_eq!(down_json["schema"], "dev-ephemeral-shutdown-receipt-v1");
    assert_eq!(down_json["stopped_nodes"].as_array().map(Vec::len), Some(3));

    // 6. `aspen verify net` positive & negative controls
    let verify_ok = std::process::Command::new(aspen_bin())
        .args(["verify", "net", "--bind", "127.0.0.1:7400", "--json"])
        .output()
        .expect("run aspen verify net");
    assert!(verify_ok.status.success());
    let verify_bad = std::process::Command::new(aspen_bin())
        .args(["verify", "net", "--bind", "0.0.0.0:7400"])
        .output()
        .expect("run aspen verify net wildcard");
    assert!(!verify_bad.status.success(), "aspen verify net must deny wildcard bind");
}

// r[verify molten.operator_workflow.consolidated_cli_and_readonly_status]
#[test]
fn preserved_molten_compatibility_cli_contracts_remain_intact() {
    for help_argv in [
        &["reliability", "evidence-bundle", "--help"][..],
        &["reliability", "verify-evidence-bundle", "--help"][..],
        &["reliability", "verify-policy-evidence", "--help"][..],
        &["reliability", "verify-production-policy", "--help"][..],
        &["dogfood", "local-node", "--help"][..],
        &["test", "catalog", "list", "--help"][..],
        &["test", "remote", "--help"][..],
        &["test", "nixos-vm", "--help"][..],
        &["test", "artifact", "list", "--help"][..],
    ] {
        let out = std::process::Command::new(molten_bin())
            .args(help_argv)
            .output()
            .expect("invoke preserved molten help");
        assert!(
            out.status.success(),
            "preserved molten command `{help_argv:?}` failed help: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }

    // Prove `molten reliability verify-policy-evidence` passes CLI argument parsing and reaches the
    // real verifier (exiting code 1 runtime failure rather than code 2 Clap parse failure).
    let dir = tempfile::tempdir().expect("tempdir");
    let fake_policy = dir.path().join("policy.preserves");
    let fake_decl = dir.path().join("decl.json");
    let fake_bundle = dir.path().join("dynamic-bundle.json");
    std::fs::write(&fake_policy, b"invalid-policy").expect("write policy");
    std::fs::write(&fake_decl, br#"{"schema":"dynamic-environment-declaration.v1"}"#).expect("write decl");
    std::fs::write(&fake_bundle, br#"{"schema":"molten.dynamic-evidence-bundle.v1"}"#).expect("write bundle");

    let verify_run = std::process::Command::new(molten_bin())
        .args(["reliability", "verify-policy-evidence", "--policy"])
        .arg(&fake_policy)
        .arg("--environment-declaration")
        .arg(&fake_decl)
        .arg("--bundle")
        .arg(&fake_bundle)
        .arg("--root")
        .arg(dir.path())
        .output()
        .expect("run molten reliability verify-policy-evidence");
    assert_eq!(
        verify_run.status.code(),
        Some(1),
        "verify-policy-evidence must parse cleanly and fail at the verifier boundary (exit 1), got {:?}: {}",
        verify_run.status.code(),
        String::from_utf8_lossy(&verify_run.stderr)
    );
}
