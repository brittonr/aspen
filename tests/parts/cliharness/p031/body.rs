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

fn admission_declaration() -> serde_json::Value {
    let hosts = (0..3)
        .map(|index| {
            serde_json::json!({
                "member": format!("member-{index}"), "node_id": format!("node:cli-{index}"),
                "address": format!("192.0.2.{}", 10 + index), "peer_port": 7400, "client_port": 7600,
                "public_port": 7500,
            })
        })
        .collect::<Vec<_>>();
    serde_json::json!({
        "schema": "molten.consensus.environment-declaration.v1", "environment": "cli-harness-lan",
        "algorithm_profile": "raft", "profile_version": "live-raft-static-v1",
        "implementation_id": "live-raft-static-v1", "voters": 3, "hosts": hosts,
    })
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
    let declaration = admission_declaration();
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

/// Assembles one `class` bundle beneath `root` from a live summary run on `source_binding_ref`.
fn admission_bundle(
    root: &std::path::Path,
    class: &str,
    source_binding_ref: &str,
) -> CliResult<(std::path::PathBuf, String)> {
    let run = format!("run-{}", &source_binding_ref[7..15]);
    std::fs::create_dir_all(root.join(&run))?;
    let rev = "0123456789abcdef0123456789abcdef01234567";
    std::fs::write(root.join(&run).join("summary.json"), serde_json::to_vec(&serde_json::json!({
        "schema": "molten.live-cohort-campaign-summary.v1", "run_id": run, "environment": "cli-harness-lan",
        "aspen_rev": rev, "mode": "live", "production_admission": "denied", "source_binding_ref": source_binding_ref,
    }))?)?;
    let input = root.join(format!("{run}-input.json"));
    std::fs::write(&input, serde_json::to_vec(&serde_json::json!({
        "schema": "molten.production-evidence-bundle-input.v1", "class": class, "environment": "cli-harness-lan",
        "aspen_rev": rev, "binding_ref": source_binding_ref,
        "entries": [{"run_id": run, "artifacts": [{"role": "summary", "path": format!("{run}/summary.json")}]}],
    }))?)?;
    let bundle = root.join(format!("{run}-bundle.json"));
    let assembled = molten_cmd()
        .args(["reliability", "evidence-bundle", "--input"])
        .arg(&input)
        .arg("--root")
        .arg(root)
        .arg("--out")
        .arg(&bundle)
        .output()?;
    assert_success(&assembled, "evidence bundle");
    let printed = stdout(&assembled);
    let evidence_ref = printed.trim().rsplit(" = ").next().ok_or("no printed evidence ref")?.to_owned();
    Ok((bundle, evidence_ref))
}

/// Exports a policy on `policy_binding` that binds `evidence_ref` for `class`, then runs the
/// evidence check over `bundle`.
fn check_policy_evidence(
    dir: &std::path::Path,
    (class, policy_binding): (&str, &str),
    (bundle, evidence_ref): &(std::path::PathBuf, String),
) -> CliResult<(std::process::Output, serde_json::Value)> {
    let evidence = serde_json::Map::from_iter([(class.to_owned(), evidence_ref.as_str().into())]);
    let registration = admission_registration(&admission_ref("failure-model"), policy_binding, evidence);
    assert_success(&export_admission_policy(dir, "evidence-policy", &registration)?, "production policy export");
    let outcome = molten_cmd()
        .args(["reliability", "verify-policy-evidence", "--policy"])
        .arg(dir.join("evidence-policy.preserves"))
        .arg("--bundle")
        .arg(bundle)
        .arg("--root")
        .arg(dir)
        .output()?;
    let printed = serde_json::from_str(stdout(&outcome).trim())?;
    Ok((outcome, printed))
}

// r[verify molten.fabric_consistency.production_evidence_binding]
#[test]
fn verify_policy_evidence_requires_bundles_assembled_for_the_policy_binding() -> CliResult<()> {
    let dir = temp_dir("production-policy-evidence")?;
    let evidenced = admission_ref("evidenced binding.json");
    let upgraded = admission_ref("upgraded binding.json");

    let matching = admission_bundle(&dir, "crash-and-restart", &evidenced)?;
    let (outcome, printed) = check_policy_evidence(&dir, ("crash-and-restart", &evidenced), &matching)?;
    assert_success(&outcome, "a bundle assembled for the policy binding");
    assert_eq!(printed["diagnostics"], serde_json::json!([]));

    let rebuilt = admission_bundle(&dir, "crash-and-restart", &upgraded)?;
    let (outcome, printed) = check_policy_evidence(&dir, ("crash-and-restart", &evidenced), &rebuilt)?;
    assert!(!outcome.status.success(), "a bundle assembled for another binding must be refused");
    let expected = format!("assembled for startup source binding {upgraded}, not the policy's {evidenced}");
    assert!(printed["diagnostics"].to_string().contains(&expected), "{printed}");
    Ok(())
}

// r[verify molten.fabric_consistency.production_disk_loss_evidence]
#[test]
fn single_member_disk_loss_runs_bundle_and_verify_as_their_own_evidence_class() -> CliResult<()> {
    let dir = temp_dir("production-disk-loss-evidence")?;
    let evidenced = admission_ref("disk-loss binding.json");
    let class = "single-member-disk-loss";
    let bundle = admission_bundle(&dir, class, &evidenced)?;
    let (outcome, printed) = check_policy_evidence(&dir, (class, &evidenced), &bundle)?;
    assert_success(&outcome, "a disk-loss bundle the policy binds");
    assert_eq!(printed["diagnostics"], serde_json::json!([]));
    // The bundle is evidence for its own class only.
    let (outcome, printed) = check_policy_evidence(&dir, ("crash-and-restart", &evidenced), &bundle)?;
    assert!(!outcome.status.success(), "a disk-loss bundle is not crash-and-restart evidence: {printed}");
    let expected = "no bundle was supplied for evidence class crash-and-restart";
    assert!(printed["diagnostics"].to_string().contains(expected), "{printed}");
    Ok(())
}
