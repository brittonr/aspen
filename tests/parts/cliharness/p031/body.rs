// Operator tooling for live Raft production admission: the policy export, the approval encoder and
// the approval verifier, run as the packaged binary. No signature made here verifies under the
// operator key pinned in-tree, so the verifier must refuse every approval these tests sign.

fn admission_ref(label: &str) -> String {
    format!("blake3:{}", blake3::hash(label.as_bytes()).to_hex())
}

fn admission_registration(environment: &str) -> serde_json::Value {
    let classes = [
        "separate-process-identity",
        "separate-durable-namespaces",
        "admitted-live-transport",
        "quorum-formation-and-loss",
        "elections",
        "commit",
        "read-currentness",
        "crash-and-restart",
        "durable-recovery",
        "snapshot-catch-up",
        "stale-epoch-fencing",
        "placement-and-membership",
        "bounded-resources",
        "operator-recovery",
    ];
    let evidence = classes
        .iter()
        .map(|class| ((*class).to_owned(), serde_json::Value::String(admission_ref(class))))
        .collect::<serde_json::Map<_, _>>();
    serde_json::json!({"environment_policies": [{
        "schema": "molten.consensus.engine-production-policy.v1",
        "policy_id": "cli-harness-policy",
        "algorithm_profile": "raft",
        "profile_version": "live-raft-static-v1",
        "implementation_id": "live-raft-static-v1",
        "environment": environment,
        "failure_model_ref": admission_ref("failure-model"),
        "evidence": evidence,
        "approval_window_seconds": 2_592_000,
        "rollback_posture": "rollback-supported",
    }]})
}

fn admission_approval_text() -> String {
    format!(
        "<consensus-engine-operator-approval-v1 \"molten.consensus.engine-operator-approval.v1\" \
         <operator \"aspen-production-approval-operator\"> <policy \"{}\"> <descriptor \"{}\"> \
         <environment \"cli-harness-lan\"> <failure-model \"{}\"> <evidence [\"{}\"]> \
         <approved-at 1800000000> <expires-at 1800086400>>",
        admission_ref("policy"),
        admission_ref("descriptor"),
        admission_ref("failure-model"),
        admission_ref("evidence"),
    )
}

// r[verify molten.fabric_consistency.production_admission_decision]
#[test]
fn production_policy_export_writes_the_canonical_policy_it_names() -> CliResult<()> {
    let dir = temp_dir("production-policy-export")?;
    let registration = dir.join("registration.json");
    std::fs::write(&registration, serde_json::to_vec(&admission_registration("cli-harness-lan"))?)?;
    let out = dir.join("policy.preserves");
    let export = molten_cmd()
        .args(["reliability", "production-policy-export", "--environment", "cli-harness-lan", "--registration"])
        .arg(&registration)
        .arg("--out")
        .arg(&out)
        .output()?;
    assert_success(&export, "production policy export");
    let printed: serde_json::Value = serde_json::from_str(stdout(&export).trim())?;
    let bytes = std::fs::read(&out)?;
    assert_eq!(printed["policy_ref"], format!("blake3:{}", blake3::hash(&bytes).to_hex()));
    // An approval must name the descriptor the shell decides against: the registered live Raft engine.
    let registry = molten_coordination_core::registry::default_consensus_engine_registry().expect("engine registry");
    let live = registry
        .entries
        .iter()
        .find(|entry| entry.profile_id == "raft" && entry.implementation_id == "live-raft-static-v1")
        .expect("the live Raft engine is registered");
    assert_eq!(printed["descriptor_ref"], live.descriptor_ref.as_str());

    let other = molten_cmd()
        .args(["reliability", "production-policy-export", "--environment", "another-lan", "--registration"])
        .arg(&registration)
        .arg("--out")
        .arg(dir.join("other.preserves"))
        .output()?;
    assert!(!other.status.success(), "an undeclared environment must not export");
    Ok(())
}

// r[verify molten.fabric_consistency.production_admission_decision]
#[test]
fn verify_production_approval_refuses_a_signature_by_any_unpinned_key() -> CliResult<()> {
    use ed25519_dalek::Signer as _;
    let dir = temp_dir("production-approval-verify")?;
    let text = dir.join("approval.pr");
    std::fs::write(&text, admission_approval_text())?;
    let approval = dir.join("approval.preserves");
    let encode = molten_cmd()
        .args(["reliability", "production-approval-encode", "--text"])
        .arg(&text)
        .arg("--out")
        .arg(&approval)
        .output()?;
    assert_success(&encode, "production approval encode");
    let bytes = std::fs::read(&approval)?;
    let key = ed25519_dalek::SigningKey::from_bytes(&[42; 32]);
    let envelope = serde_json::json!({
        "schema": "molten.consensus.signed-operator-approval.v1",
        "operator_id": "aspen-production-approval-operator",
        "approval_hex": hex::encode(&bytes),
        "signature_hex": hex::encode(key.sign(&bytes).to_bytes()),
    });
    let signed = dir.join("approval.json");
    std::fs::write(&signed, serde_json::to_vec(&envelope)?)?;
    let registration = dir.join("registration.json");
    std::fs::write(&registration, serde_json::to_vec(&admission_registration("cli-harness-lan"))?)?;
    let policy = dir.join("policy.preserves");
    assert_success(
        &molten_cmd()
            .args(["reliability", "production-policy-export", "--environment", "cli-harness-lan", "--registration"])
            .arg(&registration)
            .arg("--out")
            .arg(&policy)
            .output()?,
        "production policy export",
    );
    let declaration = dir.join("environment.json");
    std::fs::write(&declaration, b"{}")?;
    let verify = molten_cmd()
        .args(["reliability", "verify-production-approval", "--environment", "cli-harness-lan", "--at", "1800000001"])
        .arg("--policy")
        .arg(&policy)
        .arg("--environment-declaration")
        .arg(&declaration)
        .arg("--approval")
        .arg(&signed)
        .output()?;
    assert!(!verify.status.success(), "an unpinned signature must not verify");
    assert!(
        stderr(&verify).contains("does not verify under the pinned operator key"),
        "{}",
        stderr(&verify)
    );
    Ok(())
}
