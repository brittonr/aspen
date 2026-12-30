const MAX_DEV_UP_ELAPSED_MS: u64 = 2_000;

fn assert_dev_build_and_bad_listener(dir: &std::path::Path, bundle: &std::path::Path) -> Result<(), String> {
    let build = std::process::Command::new(crate::aspen_bin())
        .args(["dev", "build", "--bundle"])
        .arg(bundle)
        .arg("--json")
        .output()
        .map_err(|err| format!("run aspen dev build: {err}"))?;
    assert!(build.status.success(), "aspen dev build failed: {}", String::from_utf8_lossy(&build.stderr));
    let build_json: serde_json::Value =
        serde_json::from_slice(&build.stdout).map_err(|err| format!("build receipt json: {err}"))?;
    assert_eq!(build_json["schema"], "dev-mantle-build-receipt-v1");
    assert_eq!(build_json["cross_build_invoked"], false);

    let bad_up = std::process::Command::new(crate::aspen_bin())
        .args(["dev", "up", "--root"])
        .arg(dir.join("bad-dev"))
        .args(["--nodes", "1", "--listener", "0.0.0.0:9001"])
        .output()
        .map_err(|err| format!("run bad aspen dev up: {err}"))?;
    assert!(!bad_up.status.success(), "aspen dev up must reject non-loopback listener");
    Ok(())
}

fn assert_dev_up_deploy_down(root: &std::path::Path, bundle: &std::path::Path) -> Result<(), String> {
    let up = std::process::Command::new(crate::aspen_bin())
        .args(["dev", "up", "--root"])
        .arg(root)
        .args(["--nodes", "3", "--cluster-id", "aspen-cli-it", "--json"])
        .output()
        .map_err(|err| format!("run aspen dev up: {err}"))?;
    assert!(up.status.success(), "aspen dev up failed: {}", String::from_utf8_lossy(&up.stderr));
    let up_json: serde_json::Value =
        serde_json::from_slice(&up.stdout).map_err(|err| format!("dev up receipt json: {err}"))?;
    assert_eq!(up_json["schema"], "dev-ephemeral-startup-receipt-v1");
    assert_eq!(up_json["trust"], molten::delegation::isolation::DEV_RECEIPT_TRUST_LABEL);
    assert_eq!(up_json["nodes"].as_array().map(Vec::len), Some(3));
    let elapsed_ms = up_json["startup_elapsed_ms"]
        .as_u64()
        .ok_or_else(|| format!("missing startup_elapsed_ms in {up_json}"))?;
    assert!(elapsed_ms < MAX_DEV_UP_ELAPSED_MS, "aspen dev up exceeded 2s budget: {up_json}");

    let deploy = std::process::Command::new(crate::aspen_bin())
        .args(["dev", "deploy", "--root"])
        .arg(root)
        .arg("--bundle")
        .arg(bundle)
        .args(["--actor", "counter-it", "--json"])
        .output()
        .map_err(|err| format!("run aspen dev deploy: {err}"))?;
    assert!(deploy.status.success(), "aspen dev deploy failed: {}", String::from_utf8_lossy(&deploy.stderr));
    let deploy_json: serde_json::Value =
        serde_json::from_slice(&deploy.stdout).map_err(|err| format!("deploy json: {err}"))?;
    assert_eq!(deploy_json["schema"], "dev-ephemeral-deploy-receipt-v1");
    assert_eq!(deploy_json["target_nodes"].as_array().map(Vec::len), Some(3));

    let down = std::process::Command::new(crate::aspen_bin())
        .args(["dev", "down", "--root"])
        .arg(root)
        .arg("--json")
        .output()
        .map_err(|err| format!("run aspen dev down: {err}"))?;
    assert!(down.status.success(), "aspen dev down failed: {}", String::from_utf8_lossy(&down.stderr));
    let down_json: serde_json::Value =
        serde_json::from_slice(&down.stdout).map_err(|err| format!("down json: {err}"))?;
    assert_eq!(down_json["schema"], "dev-ephemeral-shutdown-receipt-v1");
    assert_eq!(down_json["stopped_nodes"].as_array().map(Vec::len), Some(3));
    Ok(())
}

// r[verify molten.operator_workflow.dev_cluster_and_embedded_nickel]
#[test]
fn aspen_dev_build_up_deploy_down_and_negative_bind_verify_end_to_end() {
    let dir = tempfile::tempdir().expect("tempdir");
    let root = dir.path().join("dev-3node");
    let bundle = crate::fixture_bundle().expect("canonical fixture bundle");

    assert_dev_build_and_bad_listener(dir.path(), &bundle).expect("dev build and bad listener");
    assert_dev_up_deploy_down(&root, &bundle).expect("dev up deploy down");

    let verify_ok = std::process::Command::new(crate::aspen_bin())
        .args(["verify", "net", "--bind", "127.0.0.1:7400", "--json"])
        .output()
        .expect("run aspen verify net");
    assert!(verify_ok.status.success());
    let verify_bad = std::process::Command::new(crate::aspen_bin())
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
        let out = std::process::Command::new(crate::molten_bin())
            .args(help_argv)
            .output()
            .expect("invoke preserved molten help");
        assert!(
            out.status.success(),
            "preserved molten command `{help_argv:?}` failed help: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }

    let dir = tempfile::tempdir().expect("tempdir");
    let fake_policy = dir.path().join("policy.preserves");
    let fake_decl = dir.path().join("decl.json");
    let fake_bundle = dir.path().join("dynamic-bundle.json");
    std::fs::write(&fake_policy, b"invalid-policy").expect("write policy");
    std::fs::write(&fake_decl, br#"{"schema":"dynamic-environment-declaration.v1"}"#).expect("write decl");
    std::fs::write(&fake_bundle, br#"{"schema":"molten.dynamic-evidence-bundle.v1"}"#).expect("write bundle");

    let verify_run = std::process::Command::new(crate::molten_bin())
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
