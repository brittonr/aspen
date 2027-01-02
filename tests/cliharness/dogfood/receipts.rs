use super::core::*;
use crate::suite::support::*;

pub(super) struct ReleaseReceipts {
    pub(super) octet_gate: std::path::PathBuf,
    pub(super) octet_object_corpus: std::path::PathBuf,
    pub(super) cairn_validation: std::path::PathBuf,
}

/// Spec inventory of the source root the CLI runs in, enumerated independently of the CLI.
pub(super) fn repository_spec_paths() -> CliResult<Vec<String>> {
    let root = manifest_dir();
    let mut roots = vec![std::path::PathBuf::from(".cairn/specs")];
    for change in std::fs::read_dir(root.join(".cairn/changes"))? {
        roots.push(std::path::Path::new(".cairn/changes").join(change?.file_name()).join("specs"));
    }
    let mut raw_paths = Vec::with_capacity(64);
    while let Some(relative) = roots.pop() {
        let absolute = root.join(&relative);
        if absolute.is_dir() {
            for entry in std::fs::read_dir(&absolute)? {
                roots.push(relative.join(entry?.file_name()));
            }
        } else if relative.ends_with("spec.md") {
            if raw_paths.len() >= 100_000 {
                return Err("spec inventory exceeds its bound".into());
            }
            raw_paths.push(relative);
        }
    }
    let mut paths: Vec<String> = raw_paths.into_iter().map(|path| path.display().to_string()).collect();
    paths.sort();
    debug_assert!(paths.len() <= 100_000);
    debug_assert!(paths.iter().all(|path| path.ends_with("spec.md")));
    Ok(paths)
}

pub(super) fn cli_cairn_receipt(spec_paths: &[String]) -> serde_json::Value {
    let spec_substance =
        spec_paths.iter().map(|path| serde_json::json!({"path": format!("./{path}")})).collect::<Vec<_>>();
    let mut receipt = serde_json::json!({
        "valid": true,
        "issues": [],
        "change_issues": [],
        "spec_issues": [],
        "findings": [],
        "spec_substance": spec_substance,
        "specs_validated": spec_paths.len(),
        "substance": [],
        "policy": "cairn-default",
        "layout": "cairn",
    });
    let hash = molten::pilot::digest::canonical_json_hash(&receipt);
    receipt["receipt_hash"] = serde_json::Value::String(hash);
    receipt
}

pub(super) fn promotion_inputs_dir(dir: &std::path::Path) -> CliResult<std::path::PathBuf> {
    let inputs = dir.join("promotion-inputs");
    std::fs::create_dir_all(&inputs)?;
    Ok(inputs)
}

/// Receipts a gate and a strict Cairn run over this repository (the CLI's cwd) would bind.
pub(super) fn write_release_receipts(dir: &std::path::Path) -> CliResult<ReleaseReceipts> {
    let inputs = promotion_inputs_dir(dir)?;
    let root = cap_std::fs::Dir::open_ambient_dir(manifest_dir(), cap_std::ambient_authority())?;
    let octet_object_corpus = inputs.join("object-corpus-receipt.json");
    std::fs::write(&octet_object_corpus, CLI_OBJECT_CORPUS)?;
    let octet_gate = inputs.join("octet-gate-receipt.preserves");
    let gate = molten::quality::synthetic_clean_lint_receipt_for_candidate_for_tests(
        CLI_OBJECT_CORPUS.as_bytes(),
        &root,
        &root,
    )?;
    std::fs::write(&octet_gate, molten::codec::to_text(&gate)?)?;
    let receipt_json = serde_json::to_vec(&cli_cairn_receipt(&repository_spec_paths()?))?;
    let binding = molten::pilot::release_cairn_validation_value(&molten::pilot::ReleaseCairnValidationInput {
        receipt_json: &receipt_json,
        policy_bytes: b"cli-policy",
        candidate_root: &root,
    })?;
    let cairn_validation = inputs.join("cairn-validation.preserves");
    std::fs::write(&cairn_validation, molten::codec::to_text(&binding)?)?;
    debug_assert!(octet_gate.is_file());
    debug_assert!(cairn_validation.is_file());
    Ok(ReleaseReceipts {
        octet_gate,
        octet_object_corpus,
        cairn_validation,
    })
}

pub(super) fn write_placeholder_receipts(dir: &std::path::Path) -> CliResult<ReleaseReceipts> {
    let inputs = promotion_inputs_dir(dir)?;
    let octet_gate = inputs.join("octet-placeholder.txt");
    std::fs::write(&octet_gate, "octet:external-clean-gate-required")?;
    let octet_object_corpus = inputs.join("object-corpus-placeholder.json");
    std::fs::write(&octet_object_corpus, CLI_OBJECT_CORPUS)?;
    let cairn_validation = inputs.join("cairn-placeholder.txt");
    std::fs::write(&cairn_validation, "cairn:external-strict-validate-required")?;
    Ok(ReleaseReceipts {
        octet_gate,
        octet_object_corpus,
        cairn_validation,
    })
}

pub(super) fn release_receipt_args(command: &mut std::process::Command, receipts: &ReleaseReceipts) {
    command
        .args(["--octet-gate-receipt"])
        .arg(&receipts.octet_gate)
        .args(["--octet-object-corpus"])
        .arg(&receipts.octet_object_corpus)
        .args(["--cairn-validation-receipt"])
        .arg(&receipts.cairn_validation);
}

/// Placeholder evidence yields a canonical deny receipt even though the command itself succeeds,
/// and only the canonical decision readback, never rendered stdout, gates on it.
// r[verify molten.evidence_gates.release_promote_requires_canonical_receipts]
// r[verify molten.evidence_gates.flake_checks_canonical_non_circular]
pub(super) fn placeholder_promotion_denial(
    dir: &std::path::Path,
    keys: &Keys,
    bundles: &BundleChecks,
) -> CliResult<()> {
    let receipt_path = dir.join("release-promotion-gate-placeholder.preserves");
    let mut command = molten_cmd();
    command
        .args(["dogfood", "release-promote", "--output-path"])
        .arg(dir)
        .args(["--bundle-verify"])
        .arg(&bundles.keyring_verify)
        .args(["--receipt-out"])
        .arg(&receipt_path)
        .args(["--signed-key-ledger"])
        .arg(&keys.ledger)
        .args(["--signed-key-ref"])
        .arg(&keys.key_ref)
        .args([
            "--signed-signer",
            "release-signer",
            "--signed-trust-root",
            "release-root",
            "--source-evidence",
            "source:cli-dogfood-fixture",
        ]);
    release_receipt_args(&mut command, &write_placeholder_receipts(dir)?);
    let promotion = command.output()?;
    assert_success(&promotion, "dogfood release-promote placeholder evidence emits deny receipt");
    assert!(stdout(&promotion).contains("decision=deny"));
    let receipt = molten::pilot::parse_release_promotion_gate_receipt(&read_preserves(&receipt_path)?)?;
    assert_eq!(receipt.decision, "deny");
    assert!(
        receipt
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.starts_with("cairn-validation-receipt-undecodable"))
    );
    assert!(receipt.diagnostics.iter().any(|diagnostic| diagnostic.starts_with("octet-gate-receipt-")));

    let require_pass = molten_cmd().args(["dogfood", "verify-decision"]).arg(&receipt_path).output()?;
    assert_failure(&require_pass, "verify-decision denies a canonical deny receipt");
    assert!(stderr(&require_pass).contains("records decision deny"));
    let expect_deny =
        molten_cmd().args(["dogfood", "verify-decision", "--expect", "deny"]).arg(&receipt_path).output()?;
    assert_success(&expect_deny, "verify-decision reads the canonical deny decision");

    let rendered = dir.join("release-promotion-gate-rendered.txt");
    std::fs::write(&rendered, "dogfood release-promote decision=pass\n")?;
    let rendered_check = molten_cmd().args(["dogfood", "verify-decision"]).arg(&rendered).output()?;
    assert_failure(&rendered_check, "rendered decision text is not a canonical receipt");
    Ok(())
}

pub(super) fn stale_marker_denial(dir: &std::path::Path, base: &BaseOutputs, bundles: &BundleChecks) -> CliResult<()> {
    std::fs::write(dir.join("after-nextest.txt"), "/nix/store/stale-molten-nextest\n")?;
    let stale_verify = dir.join("nix-dogfood-verify-stale.preserves");
    let verify_stale = molten_cmd()
        .args(["dogfood", "nix-release-verify", "--output-path"])
        .arg(dir)
        .args(["--evidence"])
        .arg(&base.nix_evidence)
        .args(["--receipt-out"])
        .arg(&stale_verify)
        .output()?;
    assert_success(&verify_stale, "dogfood nix-release-verify stale marker");
    let stale_receipt = molten::pilot::parse_nix_dogfood_verify_receipt(&read_preserves(&stale_verify)?)?;
    assert_eq!(stale_receipt.decision, "deny");
    assert!(
        stale_receipt
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.contains("nextest-marker-ref mismatch"))
    );
    let stale_bundle_verify_path = dir.join("release-evidence-bundle-verify-stale.preserves");
    let verify_stale_bundle = molten_cmd()
        .args(["dogfood", "release-bundle-verify", "--output-path"])
        .arg(dir)
        .args(["--bundle"])
        .arg(&bundles.path)
        .args(["--receipt-out"])
        .arg(&stale_bundle_verify_path)
        .output()?;
    assert_success(&verify_stale_bundle, "dogfood release-bundle-verify stale marker");
    let stale_bundle_receipt =
        molten::pilot::parse_release_evidence_bundle_verify_receipt(&read_preserves(&stale_bundle_verify_path)?)?;
    assert_eq!(stale_bundle_receipt.decision, "deny");
    assert!(
        stale_bundle_receipt
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.contains("nextest-marker-ref mismatch"))
    );
    Ok(())
}
