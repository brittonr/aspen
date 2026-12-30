//! A policy's evidence check over real assembled bundles: each class it binds has exactly one
//! bundle with that ref, assembled for the policy's environment and startup source binding. A
//! bundle's summaries must also have run on the binding the bundle names.

const ENV: &str = "onix-home-lan-3vm-v1";
const CLASSES: [&str; 2] = ["crash-and-restart", "elections"];

fn binding(label: &str) -> String {
    crate::codec::content_ref_from_bytes(label.as_bytes())
}

fn site(environment: &str, source_binding_ref: &str) -> super::super::content::contentfixtures::Site {
    super::super::content::contentfixtures::Site {
        environment: environment.into(),
        binding: source_binding_ref.into(),
    }
}

/// One live process-restart run on `site`, and the `class` bundle input naming it.
fn input(
    class: &str,
    site: &super::super::content::contentfixtures::Site,
) -> (super::super::bundle::Input, super::super::content::contentfixtures::Files) {
    let scenario = crate::live_reliability::intake::fixture::Scenario::restart();
    let run = super::super::content::contentfixtures::workload(scenario, "run-a", site);
    super::super::content::contentfixtures::bundled(class, site, vec![("run-a", run)])
}

fn assembled(class: &str, environment: &str, source_binding_ref: &str) -> super::super::bundle::Assembled {
    let (input, files) = input(class, &site(environment, source_binding_ref));
    super::super::content::contentfixtures::assemble(&input, &files).expect("assembled bundle")
}

/// The kernel's parse of a policy binding `evidence` on `source_binding_ref`.
fn policy(
    evidence: &[&super::super::bundle::Assembled],
    source_binding_ref: &str,
) -> molten_coordination_core::roster::ConsensusEngineProductionPolicy {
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
    molten_coordination_core::roster::parse_consensus_engine_production_policy(&value).expect("parsed policy")
}

fn check(
    policy: &molten_coordination_core::roster::ConsensusEngineProductionPolicy,
    bundles: &[&super::super::bundle::Assembled],
) -> Vec<String> {
    let verified = bundles
        .iter()
        .map(|assembled| super::super::coverage::Verified {
            bundle: &assembled.bundle,
            evidence_ref: &assembled.evidence_ref,
        })
        .collect::<Vec<_>>();
    super::super::coverage::diagnostics(policy, &verified)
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
    let (input, mut files) = input(CLASSES[0], &site(ENV, &binding("evidenced binding.json")));
    super::super::content::contentfixtures::edit(&mut files, "run-a/summary.json", |summary| {
        summary["source_binding_ref"] = binding("upgraded binding.json").into();
    });
    let outcome = super::super::content::contentfixtures::assemble(&input, &files);
    assert_eq!(outcome.err(), Some(super::super::bundle::Issue::SummaryBinding));
    assert_eq!(super::super::bundle::Issue::SummaryBinding.as_str(), "summary-binding");
}
