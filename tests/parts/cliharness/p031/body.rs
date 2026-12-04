// Operator tooling for live Raft production admission, run as the packaged binary: the policy
// export, the policy verifier that decides on one startup source binding, and the check that the
// evidence bundles a policy binds were assembled for that binding.

fn admission_ref(label: &str) -> String {
    format!("blake3:{}", blake3::hash(label.as_bytes()).to_hex())
}

const ADMISSION_CLASSES: [&str; 15] = [
    "separate-process-identity",
    "separate-durable-namespaces",
    "admitted-live-transport",
    "quorum-formation-and-loss",
    "elections",
    "commit",
    "read-currentness",
    "crash-and-restart",
    "durable-recovery",
    "single-member-disk-loss",
    "snapshot-catch-up",
    "stale-epoch-fencing",
    "placement-and-membership",
    "bounded-resources",
    "operator-recovery",
];

/// A registration whose one policy binds `evidence` on `source_binding_ref`.
fn admission_registration(
    failure_model_ref: &str,
    source_binding_ref: &str,
    evidence: serde_json::Map<String, serde_json::Value>,
) -> serde_json::Value {
    serde_json::json!({"environment_policies": [{
        "schema": "molten.consensus.engine-production-policy.v2",
        "policy_id": "cli-harness-policy",
        "algorithm_profile": "raft",
        "profile_version": "live-raft-static-v1",
        "implementation_id": "live-raft-static-v1",
        "environment": "cli-harness-lan",
        "failure_model_ref": failure_model_ref,
        "source_binding_ref": source_binding_ref,
        "evidence": evidence,
        "rollback_posture": "rollback-supported",
    }]})
}

fn every_class_evidence() -> serde_json::Map<String, serde_json::Value> {
    ADMISSION_CLASSES
        .iter()
        .map(|class| ((*class).to_owned(), serde_json::Value::String(admission_ref(class))))
        .collect()
}

fn export_admission_policy(
    dir: &std::path::Path,
    name: &str,
    registration: &serde_json::Value,
) -> CliResult<std::process::Output> {
    let path = dir.join(format!("{name}.json"));
    std::fs::write(&path, serde_json::to_vec(registration)?)?;
    Ok(molten_cmd()
        .args(["reliability", "production-policy-export", "--environment", "cli-harness-lan", "--registration"])
        .arg(&path)
        .arg("--out")
        .arg(dir.join(format!("{name}.preserves")))
        .output()?)
}

// r[verify molten.fabric_consistency.production_admission_decision]
// r[verify molten.fabric_consistency.production_admission_source_binding]
#[test]
fn production_policy_export_writes_the_canonical_policy_and_the_binding_it_admits() -> CliResult<()> {
    let dir = temp_dir("production-policy-export")?;
    let binding = admission_ref("evidenced binding.json");
    let registration = admission_registration(&admission_ref("failure-model"), &binding, every_class_evidence());
    let export = export_admission_policy(&dir, "policy", &registration)?;
    assert_success(&export, "production policy export");
    let printed: serde_json::Value = serde_json::from_str(stdout(&export).trim())?;
    let bytes = std::fs::read(dir.join("policy.preserves"))?;
    assert_eq!(printed["policy_ref"], format!("blake3:{}", blake3::hash(&bytes).to_hex()));
    assert_eq!(printed["source_binding_ref"], binding.as_str());
    // The descriptor the shell decides against: the registered live Raft engine.
    let registry = molten_coordination_core::registry::default_consensus_engine_registry().expect("engine registry");
    let live = registry
        .entries
        .iter()
        .find(|entry| entry.profile_id == "raft" && entry.implementation_id == "live-raft-static-v1")
        .expect("the live Raft engine is registered");
    assert_eq!(printed["descriptor_ref"], live.descriptor_ref.as_str());

    let mut unbound = registration.clone();
    unbound["environment_policies"][0].as_object_mut().expect("policy").remove("source_binding_ref");
    let refused = export_admission_policy(&dir, "unbound", &unbound)?;
    assert!(!refused.status.success(), "a policy without a startup source binding must not export");
    assert!(stderr(&refused).contains("source_binding_ref"), "{}", stderr(&refused));
    let mut malformed = registration;
    malformed["environment_policies"][0]["source_binding_ref"] = "binding.json".into();
    assert!(!export_admission_policy(&dir, "malformed", &malformed)?.status.success());
    Ok(())
}

// r[verify molten.fabric_consistency.production_admission_source_binding]
#[test]
fn verify_production_policy_admits_only_the_startup_source_binding_it_names() -> CliResult<()> {
    let dir = temp_dir("production-policy-verify")?;
    let declaration = admission_declaration()?;
    let declaration_ref = molten::fabric_consistency::raft::source::parse_declaration(&declaration)?.declaration_ref;
    std::fs::write(dir.join("environment.json"), serde_json::to_vec(&declaration)?)?;
    let evidenced = admission_ref("evidenced binding.json");
    let registration = admission_registration(&declaration_ref, &evidenced, every_class_evidence());
    assert_success(&export_admission_policy(&dir, "policy", &registration)?, "production policy export");
    let verify = |binding: &str| {
        molten_cmd()
            .args(["reliability", "verify-production-policy", "--environment", "cli-harness-lan"])
            .arg("--policy")
            .arg(dir.join("policy.preserves"))
            .arg("--environment-declaration")
            .arg(dir.join("environment.json"))
            .args(["--source-binding-ref", binding])
            .output()
    };
    let admitted = verify(&evidenced)?;
    assert_success(&admitted, "the evidenced runtime");
    let printed: serde_json::Value = serde_json::from_str(stdout(&admitted).trim())?;
    assert_eq!(printed["decision"], "pass");
    assert_eq!(printed["declaration_ref"], declaration_ref.as_str());

    let upgraded = admission_ref("upgraded binding.json");
    let denied = verify(&upgraded)?;
    assert!(!denied.status.success(), "an upgraded runtime must not be admitted");
    let printed: serde_json::Value = serde_json::from_str(stdout(&denied).trim())?;
    assert_eq!(printed["decision"], "deny");
    let expected = format!("admits startup source binding {evidenced}, not this node's {upgraded}");
    assert!(printed["diagnostics"].to_string().contains(&expected), "{printed}");
    Ok(())
}

/// Small retained campaign runs (`tests/fixtures/production-evidence`, generated and checked by the
/// library test `committed_cli_fixtures_are_the_generated_runs`): a process restart, a disk loss,
/// and a replay, membership-probe, runbook and soak run of the `cli-harness-lan` fixture cohort.
fn evidence_fixtures() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/production-evidence")
}

/// The startup source binding every fixture member signed its readiness on.
fn fixture_binding() -> String {
    admission_ref("source-binding")
}

/// Every regular file beneath `run`, by its `/`-separated path relative to it; at most the 64
/// artifacts a bundled run may list.
fn run_files(run: &std::path::Path) -> CliResult<std::collections::BTreeSet<String>> {
    let mut found = std::collections::BTreeSet::new();
    let mut pending = vec![run.to_path_buf()];
    while let Some(directory) = pending.pop() {
        if found.len() + pending.len() > 64 {
            return Err("fixture run exceeds the bundle's artifact bound".into());
        }
        for entry in std::fs::read_dir(&directory)? {
            let path = entry?.path();
            if path.is_dir() {
                pending.push(path);
                continue;
            }
            found.insert(path.strip_prefix(run)?.to_string_lossy().into_owned());
        }
    }
    Ok(found)
}

/// Runs `evidence-bundle` for a `class` bundle on the fixture binding of every file of `runs`
/// beneath `root`, against the fixture declaration, writing the input and bundle into `dir`.
fn assemble_bundle(
    dir: &std::path::Path,
    root: &std::path::Path,
    (class, runs): (&str, &[&str]),
) -> CliResult<(std::process::Output, std::path::PathBuf)> {
    assemble_bundle_against(dir, root, (class, runs), &fixture_declaration())
}

/// [`assemble_bundle`] against the environment declaration at `declaration`.
fn assemble_bundle_against(
    dir: &std::path::Path,
    root: &std::path::Path,
    (class, runs): (&str, &[&str]),
    declaration: &std::path::Path,
) -> CliResult<(std::process::Output, std::path::PathBuf)> {
    let entries = runs
        .iter()
        .map(|run| {
            let artifacts: Vec<_> = run_files(&root.join(run))?
                .iter()
                .map(|path| serde_json::json!({"role": path.replace('/', "."), "path": format!("{run}/{path}")}))
                .collect();
            Ok(serde_json::json!({"run_id": run, "artifacts": artifacts}))
        })
        .collect::<CliResult<Vec<_>>>()?;
    let name = format!("{class}-{}", runs.join("+"));
    let input = dir.join(format!("{name}-input.json"));
    std::fs::write(&input, serde_json::to_vec(&serde_json::json!({
        "schema": "molten.production-evidence-bundle-input.v1", "class": class, "environment": "cli-harness-lan",
        "aspen_rev": "0123456789abcdef0123456789abcdef01234567", "binding_ref": fixture_binding(), "entries": entries,
    }))?)?;
    let bundle = dir.join(format!("{name}-bundle.json"));
    let assembled = molten_cmd()
        .args(["reliability", "evidence-bundle", "--input"])
        .arg(&input)
        .arg("--environment-declaration")
        .arg(declaration)
        .arg("--root")
        .arg(root)
        .arg("--out")
        .arg(&bundle)
        .output()?;
    Ok((assembled, bundle))
}

/// An assembled `class` bundle of `runs` beneath `root` and its printed `evidence.<class>` ref.
fn admission_bundle(
    dir: &std::path::Path,
    root: &std::path::Path,
    (class, runs): (&str, &[&str]),
) -> CliResult<(std::path::PathBuf, String)> {
    let (assembled, bundle) = assemble_bundle(dir, root, (class, runs))?;
    assert_success(&assembled, "evidence bundle");
    let printed = stdout(&assembled);
    let evidence_ref = printed.trim().rsplit(" = ").next().ok_or("no printed evidence ref")?.to_owned();
    Ok((bundle, evidence_ref))
}

/// Exports a policy on `policy_binding` that binds `evidence_ref` for `class` and the fixture
/// declaration as its failure model, then runs the evidence check over `bundle` with its artifacts
/// beneath `root`.
fn check_policy_evidence(
    (dir, root): (&std::path::Path, &std::path::Path),
    (class, policy_binding): (&str, &str),
    (bundle, evidence_ref): &(std::path::PathBuf, String),
) -> CliResult<(std::process::Output, serde_json::Value)> {
    let evidence = serde_json::Map::from_iter([(class.to_owned(), evidence_ref.as_str().into())]);
    let failure_model = molten::fabric_consistency::raft::source::parse_declaration(&admission_declaration()?)?;
    let registration = admission_registration(&failure_model.declaration_ref, policy_binding, evidence);
    assert_success(&export_admission_policy(dir, "evidence-policy", &registration)?, "production policy export");
    let outcome = molten_cmd()
        .args(["reliability", "verify-policy-evidence", "--policy"])
        .arg(dir.join("evidence-policy.preserves"))
        .arg("--environment-declaration")
        .arg(fixture_declaration())
        .arg("--bundle")
        .arg(bundle)
        .arg("--root")
        .arg(root)
        .output()?;
    let printed = serde_json::from_str(stdout(&outcome).trim()).unwrap_or(serde_json::Value::Null);
    Ok((outcome, printed))
}

// r[verify molten.fabric_consistency.production_evidence_binding]
// r[verify molten.fabric_consistency.production_evidence_content]
#[test]
fn verify_policy_evidence_requires_bundles_assembled_for_the_policy_binding() -> CliResult<()> {
    let dir = temp_dir("production-policy-evidence")?;
    let (root, evidenced) = (evidence_fixtures(), fixture_binding());
    let upgraded = admission_ref("upgraded binding.json");
    let matching = admission_bundle(&dir, &root, ("crash-and-restart", &["fixture-process-restart"]))?;
    let (outcome, printed) = check_policy_evidence((&dir, &root), ("crash-and-restart", &evidenced), &matching)?;
    assert_success(&outcome, "a bundle of a re-imported run on the policy binding");
    assert_eq!(printed["diagnostics"], serde_json::json!([]));

    let (outcome, printed) = check_policy_evidence((&dir, &root), ("crash-and-restart", &upgraded), &matching)?;
    assert!(!outcome.status.success(), "a bundle assembled for another binding must be refused");
    let expected = format!("assembled for startup source binding {evidenced}, not the policy's {upgraded}");
    assert!(printed["diagnostics"].to_string().contains(&expected), "{printed}");
    Ok(())
}

// r[verify molten.fabric_consistency.production_disk_loss_evidence]
// r[verify molten.fabric_consistency.production_evidence_classes]
#[test]
fn single_member_disk_loss_runs_bundle_and_verify_as_their_own_evidence_class() -> CliResult<()> {
    let dir = temp_dir("production-disk-loss-evidence")?;
    let (root, evidenced) = (evidence_fixtures(), fixture_binding());
    let class = "single-member-disk-loss";
    let bundle = admission_bundle(&dir, &root, (class, &["fixture-disk-loss"]))?;
    let (outcome, printed) = check_policy_evidence((&dir, &root), (class, &evidenced), &bundle)?;
    assert_success(&outcome, "a disk-loss bundle the policy binds");
    assert_eq!(printed["diagnostics"], serde_json::json!([]));
    // The bundle is evidence for its own class only, and its run assembles for no other class.
    let (outcome, printed) = check_policy_evidence((&dir, &root), ("crash-and-restart", &evidenced), &bundle)?;
    assert!(!outcome.status.success(), "a disk-loss bundle is not crash-and-restart evidence: {printed}");
    let expected = "no bundle was supplied for evidence class crash-and-restart";
    assert!(printed["diagnostics"].to_string().contains(expected), "{printed}");
    let (assembled, _) = assemble_bundle(&dir, &root, ("crash-and-restart", &["fixture-disk-loss"]))?;
    assert_failure(&assembled, "a disk-loss run as crash-and-restart evidence");
    assert!(stderr(&assembled).contains("bundle-denied:run-kind-inadmissible"), "{}", stderr(&assembled));
    Ok(())
}
