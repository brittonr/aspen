// Bundle content verification as the packaged binary runs it: each scenario family's retained run
// is re-judged when bundled and when re-verified, and a bundle whose runs are metadata, lack their
// summary, are of an inadmissible kind, or were tampered with is refused.

/// A run label, the files of the fixture run it keeps, the class it is bundled for, and the denial.
type ContentCase = (&'static str, fn(&str) -> bool, &'static str, &'static str);

/// Copies the fixture `run` beneath `root`, keeping the files `keep` admits.
fn copy_fixture_run(root: &std::path::Path, run: &str, keep: impl Fn(&str) -> bool) -> CliResult<()> {
    let source = evidence_fixtures().join(run);
    for path in run_files(&source)?.iter().filter(|path| keep(path)) {
        let target = root.join(run).join(path);
        std::fs::create_dir_all(target.parent().ok_or("run directory")?)?;
        std::fs::copy(source.join(path), target)?;
    }
    Ok(())
}

fn verify_bundle(bundle: &std::path::Path, root: &std::path::Path) -> CliResult<std::process::Output> {
    Ok(molten_cmd()
        .args(["reliability", "verify-evidence-bundle", "--bundle"])
        .arg(bundle)
        .arg("--root")
        .arg(root)
        .output()?)
}

// r[verify molten.fabric_consistency.production_evidence_content]
// r[verify molten.fabric_consistency.production_evidence_classes]
#[test]
fn evidence_bundles_rejudge_every_non_workload_scenario() -> CliResult<()> {
    let (dir, root) = (temp_dir("production-evidence-scenarios")?, evidence_fixtures());
    let cases = [
        ("stale-epoch-fencing", "fixture-stale-epoch-replay"),
        ("placement-and-membership", "fixture-membership-probes"),
        ("operator-recovery", "fixture-operator-recovery"),
        ("bounded-resources", "fixture-resource-soak"),
    ];
    for (class, run) in cases {
        let (bundle, evidence_ref) = admission_bundle(&dir, &root, (class, &[run]))?;
        let verified = verify_bundle(&bundle, &root)?;
        assert_success(&verified, &format!("{class} bundle re-verification"));
        assert_eq!(stdout(&verified).trim(), format!("evidence.{class} = {evidence_ref}"));
        let (refused, _) = assemble_bundle(&dir, &root, ("crash-and-restart", &[run]))?;
        assert_failure(&refused, &format!("{run} as crash-and-restart evidence"));
    }
    Ok(())
}

// r[verify molten.fabric_consistency.production_evidence_content]
#[test]
fn evidence_bundle_refuses_runs_whose_content_does_not_prove_the_class() -> CliResult<()> {
    let dir = temp_dir("production-evidence-content")?;
    let run = "fixture-process-restart";
    let cases: [ContentCase; 3] = [
        ("metadata-only", |path| path == "summary.json", "crash-and-restart", "bundle-denied:run-content-missing"),
        ("summary-less", |path| path != "summary.json", "crash-and-restart", "bundle-denied:run-summary-missing"),
        ("inadmissible", |_| true, "durable-recovery", "bundle-denied:run-kind-inadmissible"),
    ];
    for (label, keep, class, expected) in cases {
        let root = dir.join(label);
        copy_fixture_run(&root, run, keep)?;
        let (assembled, _) = assemble_bundle(&dir, &root, (class, &[run]))?;
        assert_failure(&assembled, label);
        assert!(stderr(&assembled).contains(expected), "{label}: {}", stderr(&assembled));
    }
    let root = dir.join("tampered");
    copy_fixture_run(&root, run, |_| true)?;
    let (bundle, _) = admission_bundle(&dir, &root, ("crash-and-restart", &[run]))?;
    let history = root.join(run).join("live-reliability/history.json");
    let mut bytes = std::fs::read(&history)?;
    bytes.push(b'\n');
    std::fs::write(&history, bytes)?;
    let verified = verify_bundle(&bundle, &root)?;
    assert_failure(&verified, "a tampered artifact");
    assert!(stderr(&verified).contains("bundle-denied:digest"), "{}", stderr(&verified));
    Ok(())
}

// r[verify molten.fabric_consistency.production_evidence_content]
// r[verify molten.fabric_consistency.production_evidence_binding]
#[test]
fn verify_policy_evidence_refuses_a_bundle_whose_run_is_only_its_summary() -> CliResult<()> {
    let dir = temp_dir("production-evidence-metadata")?;
    let (root, run) = (dir.join("runs"), "fixture-process-restart");
    copy_fixture_run(&root, run, |path| path == "summary.json")?;
    let summary = std::fs::read(root.join(run).join("summary.json"))?;
    // The digested document assembly would have written, had it not re-judged the run.
    let bundle = dir.join("metadata-bundle.json");
    std::fs::write(&bundle, serde_json::to_vec(&serde_json::json!({
        "schema": "molten.production-evidence-bundle.v1", "class": "crash-and-restart",
        "environment": "cli-harness-lan", "aspen_rev": "0123456789abcdef0123456789abcdef01234567",
        "binding_ref": fixture_binding(),
        "entries": [{"run_id": run, "artifacts": [{"role": "summary.json", "path": format!("{run}/summary.json"),
            "blake3": format!("blake3:{}", blake3::hash(&summary).to_hex())}]}],
    }))?)?;
    let claimed = (bundle, admission_ref("metadata-only evidence"));
    let (outcome, _) = check_policy_evidence((&dir, &root), ("crash-and-restart", &fixture_binding()), &claimed)?;
    assert_failure(&outcome, "a metadata-only bundle the policy binds");
    assert!(stderr(&outcome).contains("bundle-denied:run-content-missing"), "{}", stderr(&outcome));
    Ok(())
}
