use crate::suite::support::*;

/// The diagnostic a source-gate consumer gave when it looked for a workspace in its working
/// directory.
const UNDERIVABLE_METADATA: &str = "cannot derive current Octet workspace metadata";

/// The packaged executable run the way a deployed node runs it: a systemd unit's working directory
/// is its state root or `/`, never a checkout, so nothing named `Cargo.toml` is reachable from it.
fn packaged_molten_cmd(cwd: &std::path::Path) -> std::process::Command {
    let mut command = std::process::Command::new(env!("CARGO_BIN_EXE_molten"));
    command.current_dir(cwd);
    command
}

/// An empty working directory outside this repository.
fn outside_repository(label: &str) -> CliResult<(crate::test_support::ProcessWorkspace, std::path::PathBuf)> {
    let dir = temp_dir(label)?;
    let cwd = dir.join("deployed-cwd");
    std::fs::create_dir(&cwd)?;
    if cwd.starts_with(manifest_dir()) || std::fs::read_dir(&cwd)?.next().is_some() {
        return Err(test_error("packaged-style run needs an empty working directory outside the repository"));
    }
    Ok((dir, cwd))
}

/// Asserts the command's stdout and stderr name no workspace manifest or workspace-metadata
/// diagnostic. This inspects diagnostic text only; it cannot observe a silent file read.
fn assert_no_workspace_diagnostic(output: &std::process::Output, label: &str) {
    for text in [stdout(output), stderr(output)] {
        assert!(!text.contains("Cargo.toml"), "{label} named a workspace manifest in its output:\n{text}");
        assert!(!text.contains("workspace metadata"), "{label} reported a workspace-metadata diagnostic:\n{text}");
    }
}

fn packaged_node_init(cwd: &std::path::Path, root: &std::path::Path) -> CliResult<()> {
    let init = packaged_molten_cmd(cwd)
        .args(["node", "init", "--state-root"])
        .arg(root)
        .args(["--node-id", "node:packaged"])
        .output()?;
    assert_success(&init, "packaged node init");
    assert_no_workspace_diagnostic(&init, "packaged node init");
    Ok(())
}

/// Runs packaged startup and asserts it denied before writing any startup or lifecycle evidence.
fn assert_packaged_startup_denied(cwd: &std::path::Path, root: &std::path::Path, reason: &str) -> CliResult<()> {
    let startup = cwd.join("startup.preserves");
    let run = packaged_molten_cmd(cwd)
        .args(["node", "run", "--state-root"])
        .arg(root)
        .args(["--startup-out"])
        .arg(&startup)
        .output()?;
    assert!(!run.status.success(), "packaged startup without authenticated source evidence must deny");
    assert!(stderr(&run).contains(reason), "packaged startup denial names {reason}:\n{}", stderr(&run));
    assert_no_workspace_diagnostic(&run, "packaged node run");
    assert!(!startup.exists(), "a denied startup writes no startup receipt");
    assert!(!root.join("startup-receipt.preserves").exists(), "a denied startup records no admitted startup");
    assert!(!root.join("control/node.lock.preserves").exists(), "a denied startup takes no node lock");
    Ok(())
}

// r[verify molten.octet_source_gate_receipt_validation.spec.built_workspace_identity]
// r[verify molten.audit_f02.real_evidence]
#[test]
fn packaged_node_startup_outside_repository_denies_without_authenticated_source_gate() -> CliResult<()> {
    let (dir, cwd) = outside_repository("packaged-node-startup")?;
    let root = dir.join("state");
    packaged_node_init(&cwd, &root)?;
    assert_packaged_startup_denied(&cwd, &root, "source-gate-trust.json")?;

    // A self-selected trust document naming no immutable producer output is still no evidence.
    std::fs::write(
        root.join("source-gate-trust.json"),
        serde_json::to_vec(&serde_json::json!({
            "schema": "molten-node-source-trust-v1",
            "nix": "/run/current-system/sw/bin/nix",
            "output": cwd.display().to_string(),
            "public_key": "packaged-test:AAAA",
            "selection": {
                "binding_ref": test_ref("binding")?,
                "policy_ref": test_ref("policy")?,
                "profile_ref": test_ref("profile")?,
            },
        }))?,
    )?;
    assert_packaged_startup_denied(&cwd, &root, "immutable store output")
}

/// Validates `gate` for the node control gate from `cwd`, returning the process output and the
/// written `octet-source-gate-validation-v1` text.
fn packaged_control_gate_validation(
    cwd: &std::path::Path,
    gate: &std::path::Path,
) -> CliResult<(std::process::Output, String)> {
    let receipt = gate.with_extension("validation.preserves");
    let output = packaged_molten_cmd(cwd)
        .args([
            "test",
            "octet",
            "source-gate",
            "validate",
            "--consumer",
            "node-control-gate",
            "--subject",
        ])
        .arg(test_ref("packaged-control-subject")?)
        .args(["--gate-receipt"])
        .arg(gate)
        .args(["--receipt-out"])
        .arg(&receipt)
        .output()?;
    assert_no_workspace_diagnostic(&output, "packaged source-gate validation");
    let validation = read_preserves(&receipt)?;
    assert_eq!(molten::journal::artifact_kind(&validation), "octet-source-gate-validation");
    let text = molten::codec::to_text(&validation)?;
    debug_assert!(!text.is_empty());
    Ok((output, text))
}

/// Replaces the gate receipt's Octet configuration hash with a different well-formed one.
fn with_foreign_config_hash(text: &str) -> CliResult<String> {
    let field = text.find("config-hash").ok_or_else(|| test_error("gate receipt has no config hash"))?;
    let start = field
        .saturating_add(text[field..].find("\"b3:").ok_or_else(|| test_error("config hash is not a b3 ref"))?)
        .saturating_add(4);
    let end = start.saturating_add(64);
    let foreign = blake3::hash(b"foreign octet configuration").to_hex().to_string();
    if text.get(start..end).is_none_or(|current| current == foreign) {
        return Err(test_error("config hash is not replaceable"));
    }
    Ok(format!("{}{foreign}{}", &text[..start], &text[end..]))
}

// r[verify molten.octet_source_gate_receipt_validation.spec.built_workspace_identity]
#[test]
fn packaged_source_gate_validation_outside_repository_binds_built_workspace() -> CliResult<()> {
    let (dir, cwd) = outside_repository("packaged-source-gate")?;
    let clean = molten::codec::to_text(&molten::quality::synthetic_clean_lint_receipt_for_tests()?)?;
    let gate = dir.join("gate.preserves");
    std::fs::write(&gate, &clean)?;
    let (pass, pass_text) = packaged_control_gate_validation(&cwd, &gate)?;
    assert_success(&pass, "packaged node-control-gate validation");
    assert!(!pass_text.contains(UNDERIVABLE_METADATA), "{pass_text}");
    assert!(stdout(&pass).contains("octet source gate validation pass"));

    // Fail-closed survives: a receipt for another Octet configuration still denies.
    let foreign = dir.join("foreign-gate.preserves");
    std::fs::write(&foreign, with_foreign_config_hash(&clean)?)?;
    let (deny, deny_text) = packaged_control_gate_validation(&cwd, &foreign)?;
    assert!(!deny.status.success(), "a foreign-config gate receipt must deny");
    assert!(deny_text.contains("config hash is stale or missing"), "{deny_text}");
    assert!(!deny_text.contains(UNDERIVABLE_METADATA), "{deny_text}");
    Ok(())
}

/// An empty directory outside the repository that then receives another checkout's root
/// `Cargo.toml` and `dylint.toml`: well-formed Octet configuration that differs from the built one.
fn foreign_checkout(label: &str) -> CliResult<(crate::test_support::ProcessWorkspace, std::path::PathBuf)> {
    let (dir, cwd) = outside_repository(label)?;
    for file in ["Cargo.toml", "dylint.toml"] {
        let built = std::fs::read_to_string(manifest_dir().join(file))?;
        std::fs::write(cwd.join(file), format!("{built}\n# foreign checkout\n"))?;
    }
    Ok((dir, cwd))
}

/// A working directory holding another checkout's manifests changes nothing: validation still binds
/// the built configuration, so a fallback that preferred the working directory's files would fail.
// r[verify molten.octet_source_gate_receipt_validation.spec.built_workspace_identity]
#[test]
fn packaged_source_gate_validation_ignores_foreign_manifests_in_working_directory() -> CliResult<()> {
    let (dir, cwd) = foreign_checkout("packaged-foreign-cwd")?;
    let built_gate = dir.join("built-gate.preserves");
    let clean = molten::quality::synthetic_clean_lint_receipt_for_tests()?;
    std::fs::write(&built_gate, molten::codec::to_text(&clean)?)?;
    let (pass, pass_text) = packaged_control_gate_validation(&cwd, &built_gate)?;
    assert_success(&pass, "validation beside foreign manifests binds the built configuration");
    assert!(stdout(&pass).contains("octet source gate validation pass"), "{pass_text}");

    // A receipt for the working directory's configuration is not a receipt for this executable.
    let cwd_root = cap_std::fs::Dir::open_ambient_dir(&cwd, cap_std::ambient_authority())?;
    let cwd_gate = molten::quality::synthetic_clean_lint_receipt_for_candidate_for_tests(
        CLI_OBJECT_CORPUS.as_bytes(),
        &cwd_root,
        &cwd_root,
    )?;
    let foreign = dir.join("cwd-config-gate.preserves");
    std::fs::write(&foreign, molten::codec::to_text(&cwd_gate)?)?;
    let (deny, deny_text) = packaged_control_gate_validation(&cwd, &foreign)?;
    assert!(!deny.status.success(), "a gate for the working directory's configuration must deny");
    assert!(deny_text.contains("config hash is stale or missing"), "{deny_text}");
    Ok(())
}
