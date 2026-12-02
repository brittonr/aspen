//! A policy's evidence check over real assembled bundles: each class it binds has exactly one
//! bundle with that ref, assembled for the policy's environment and startup source binding. A
//! bundle's summaries must also have run on the binding the bundle names.

type Files = std::collections::BTreeMap<String, Vec<u8>>;

const ENV: &str = "onix-home-lan-3vm-v1";
const REV: &str = "0123456789abcdef0123456789abcdef01234567";
const CLASSES: [&str; 2] = ["crash-and-restart", "elections"];

fn binding(label: &str) -> String {
    crate::preserves_rail::content_ref_from_bytes(label.as_bytes())
}

/// One live run of `class` on `source_binding_ref`, its summary and the bundle input naming it.
fn assembled(class: &str, environment: &str, source_binding_ref: &str) -> super::bundle::Assembled {
    let summary = serde_json::json!({
        "schema": super::SUMMARY_SCHEMA, "run_id": "run-a", "environment": environment, "aspen_rev": REV,
        "mode": "live", "production_admission": "denied", "source_binding_ref": source_binding_ref,
    });
    let files = Files::from([("run-a/summary.json".into(), serde_json::to_vec(&summary).expect("summary"))]);
    let input: super::bundle::Input = serde_json::from_value(serde_json::json!({
        "schema": super::bundle::INPUT_SCHEMA, "class": class, "environment": environment, "aspen_rev": REV,
        "binding_ref": source_binding_ref,
        "entries": [{"run_id": "run-a", "artifacts": [{"role": "summary", "path": "run-a/summary.json"}]}],
    }))
    .expect("bundle input");
    super::bundle::assemble(&input, &mut |path: &str| files.get(path).cloned().ok_or(super::bundle::Issue::Read))
        .expect("assembled bundle")
}

/// The kernel's parse of a policy binding `evidence` on `source_binding_ref`.
fn policy(
    evidence: &[&super::bundle::Assembled],
    source_binding_ref: &str,
) -> molten_coordination_core::registry::ConsensusEngineProductionPolicy {
    let bound = evidence
        .iter()
        .map(|assembled| (assembled.bundle.class.clone(), assembled.evidence_ref.clone()))
        .collect::<std::collections::BTreeMap<_, _>>();
    let registration = serde_json::json!({"environment_policies": [{
        "schema": "molten.consensus.engine-production-policy.v2", "policy_id": "coverage-policy",
        "algorithm_profile": "raft", "profile_version": "live-raft-static-v1", "implementation_id": "live-raft-static-v1",
        "environment": ENV, "failure_model_ref": binding("failure-model"), "source_binding_ref": source_binding_ref,
        "evidence": bound, "rollback_posture": "rollback-supported",
    }]});
    let value = crate::fabric_consistency::raft::source::production_policy_value(&registration, ENV).expect("policy");
    molten_coordination_core::registry::parse_consensus_engine_production_policy(&value).expect("parsed policy")
}

fn check(
    policy: &molten_coordination_core::registry::ConsensusEngineProductionPolicy,
    bundles: &[&super::bundle::Assembled],
) -> Vec<String> {
    let verified = bundles
        .iter()
        .map(|assembled| super::coverage::Verified {
            bundle: &assembled.bundle,
            evidence_ref: &assembled.evidence_ref,
        })
        .collect::<Vec<_>>();
    super::coverage::diagnostics(policy, &verified)
}

// r[verify molten.fabric_consistency.production_evidence_binding]
#[test]
fn bundles_assembled_for_the_policy_binding_cover_it_exactly() {
    let evidenced = binding("evidenced binding.json");
    let [crash, elections] = CLASSES.map(|class| assembled(class, ENV, &evidenced));
    let policy = policy(&[&crash, &elections], &evidenced);
    assert_eq!(check(&policy, &[&crash, &elections]), Vec::<String>::new());
    assert_eq!(check(&policy, &[&elections, &crash]), Vec::<String>::new(), "supply order is free");

    assert_eq!(check(&policy, &[&crash]), vec![
        "no bundle was supplied for evidence class elections, which the policy binds".to_owned()
    ]);
    assert_eq!(check(&policy, &[&crash, &crash, &elections]), vec![
        "2 bundles were supplied for evidence class crash-and-restart".to_owned()
    ]);
}

// r[verify molten.fabric_consistency.production_evidence_binding]
#[test]
fn a_bundle_assembled_for_another_binding_or_environment_is_refused() {
    let evidenced = binding("evidenced binding.json");
    let upgraded = binding("upgraded binding.json");
    let crash = assembled(CLASSES[0], ENV, &evidenced);
    let rebuilt = assembled(CLASSES[1], ENV, &upgraded);
    let policy = policy(&[&crash, &rebuilt], &evidenced);
    let expected = format!(
        "bundle evidence.elections was assembled for startup source binding {upgraded}, not the policy's {evidenced}"
    );
    assert_eq!(check(&policy, &[&crash, &rebuilt]), vec![expected]);

    let elsewhere = assembled(CLASSES[1], "another-lan", &evidenced);
    let text = check(&policy, &[&crash, &elsewhere]).join(";");
    assert!(text.contains("assembled for environment another-lan"), "{text}");
    assert!(text.contains("is not the ref the policy binds for elections"), "{text}");
}

// r[verify molten.fabric_consistency.production_evidence_binding]
#[test]
fn a_bundle_whose_summaries_ran_on_another_binding_does_not_assemble() {
    let summary = serde_json::json!({
        "schema": super::SUMMARY_SCHEMA, "run_id": "run-a", "environment": ENV, "aspen_rev": REV,
        "mode": "live", "production_admission": "denied", "source_binding_ref": binding("upgraded binding.json"),
    });
    let bytes = serde_json::to_vec(&summary).expect("summary");
    let input: super::bundle::Input = serde_json::from_value(serde_json::json!({
        "schema": super::bundle::INPUT_SCHEMA, "class": CLASSES[0], "environment": ENV, "aspen_rev": REV,
        "binding_ref": binding("evidenced binding.json"),
        "entries": [{"run_id": "run-a", "artifacts": [{"role": "summary", "path": "run-a/summary.json"}]}],
    }))
    .expect("bundle input");
    let outcome = super::bundle::assemble(&input, &mut |_: &str| Ok(bytes.clone()));
    assert_eq!(outcome.err(), Some(super::bundle::Issue::SummaryBinding));
    assert_eq!(super::bundle::Issue::SummaryBinding.as_str(), "summary-binding");
}
