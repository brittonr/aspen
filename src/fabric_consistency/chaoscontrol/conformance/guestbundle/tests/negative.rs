//! Each denial names its typed reason. Forged cases stay coherently signed, so the named check,
//! not a stale signature or digest, is what denies them.

type ExpectedReplay = super::super::ExpectedReplay;
type ImportIssue = super::super::ImportIssue;
type Forger = super::forge::Forger;

fn denied(forge: &Forger) -> ImportIssue {
    forge.import().expect_err("forged evidence must be denied")
}

#[test]
fn tampered_bundle_or_trust_bytes_fail_the_campaign_signature() {
    let mut inputs = super::fixture::real_inputs();
    inputs.bundle = inputs.bundle.replacen("\"verdict\": \"pass\"", "\"verdict\": \"fail\"", 1);
    assert_eq!(super::super::import(&inputs).unwrap_err(), ImportIssue::Signature);
    let mut inputs = super::fixture::real_inputs();
    inputs.trust = inputs.trust.replacen("long-term-key-custody", "long-term-key-custodx", 1);
    assert_eq!(super::super::import(&inputs).unwrap_err(), ImportIssue::Signature);
    let mut inputs = super::fixture::real_inputs();
    inputs.bundle_signature = Forger::new().sign(inputs.bundle.as_bytes());
    assert_eq!(super::super::import(&inputs).unwrap_err(), ImportIssue::Signature);
}

#[test]
fn trust_outside_the_disposable_experimental_key_class_is_denied() {
    let mut forge = Forger::new();
    forge.trust(|trust| trust.key_class = "operator-production".into());
    assert_eq!(denied(&forge), ImportIssue::Trust);
    let mut forge = Forger::new();
    forge.trust(|trust| trust.non_claims.retain(|claim| claim != "release-signing"));
    assert_eq!(denied(&forge), ImportIssue::Trust);
    let mut forge = Forger::new();
    forge.expected(|expected| expected.campaign_public_key = "ssh-rsa AAAAB3NzaC1yc2E".into());
    assert_eq!(denied(&forge), ImportIssue::Trust);
}

// r[verify molten.testing.chaoscontrol_smr_profile]
#[test]
fn declared_sources_that_do_not_name_the_expected_closure_are_denied() {
    let mut inputs = super::fixture::real_inputs();
    super::fixture::with_q2_closure(&mut inputs);
    let mut expected: super::super::ExpectedGuestExecution = serde_json::from_str(&inputs.expected).unwrap();
    expected.closure.manifest_ref = super::fixture::Q2_MANIFEST_REF.into();
    expected.closure.executable_ref = super::fixture::Q2_EXECUTABLE_REF.into();
    inputs.expected = serde_json::to_string(&expected).unwrap();
    assert_eq!(super::super::import(&inputs).unwrap_err(), ImportIssue::Consumer);
    let mut forge = Forger::new();
    forge.expected(|expected| expected.closure.executable_ref = super::fixture::Q2_EXECUTABLE_REF.into());
    assert_eq!(denied(&forge), ImportIssue::Consumer);
}

// r[verify molten.consensus.chaoscontrol_chain_observation]
#[test]
fn dropped_events_and_missing_or_open_drains_are_observer_failures() {
    let mut forge = Forger::new();
    forge.member("drains", |drains| drains[1]["dropped"] = 1.into());
    assert_eq!(denied(&forge), ImportIssue::Observer);
    let mut forge = Forger::new();
    forge.member("observations", |records| records[0]["dropped"] = 1.into());
    assert_eq!(denied(&forge), ImportIssue::Observer);
    let mut forge = Forger::new();
    forge.member("drains", |drains| {
        drains.as_array_mut().unwrap().pop();
    });
    assert_eq!(denied(&forge), ImportIssue::Observer);
    let mut forge = Forger::new();
    forge.member("drains", |drains| drains[2]["final_drain"] = false.into());
    assert_eq!(denied(&forge), ImportIssue::Observer);
}

#[test]
fn profile_boundary_or_fault_schedule_mismatch_is_denied() {
    let mut forge = Forger::new();
    forge.expected(|expected| expected.workload.bounds.maximum_commands += 1);
    assert_eq!(denied(&forge), ImportIssue::Profile);
    let mut forge = Forger::new();
    forge.expected(|expected| expected.boundary_ref = super::fixture::EXECUTION_REF.into());
    assert_eq!(denied(&forge), ImportIssue::Profile);
    let mut forge = Forger::new();
    forge.expected(|expected| expected.fault_schedule_ref = None);
    assert_eq!(denied(&forge), ImportIssue::Profile);
}

// r[verify molten.consensus.chaoscontrol_safety]
#[test]
fn pass_verdict_over_divergent_observations_is_overreach() {
    let mut forge = Forger::new();
    forge.member("observations", |records| {
        let record = &mut records[3];
        let mut chain: chaoscontrol_smr::ChainObservation =
            serde_json::from_slice(&serde_json::from_value::<Vec<u8>>(record["projection"].clone()).unwrap()).unwrap();
        chain.application_state_ref = super::fixture::EXECUTION_REF.into();
        let bytes = serde_json::to_vec(&chain).unwrap();
        record["projection_ref"] = chaoscontrol_smr::observation::projection_ref(&bytes).into();
        record["projection"] = serde_json::to_value(bytes).unwrap();
    });
    forge.rehistory();
    assert_eq!(forge.bundle_value().verdict, chaoscontrol_smr::SafetyVerdict::Pass);
    assert_eq!(denied(&forge), ImportIssue::Verdict);
    let mut forge = Forger::new();
    forge.expected(|expected| expected.verdict = chaoscontrol_smr::SafetyVerdict::Fail);
    assert_eq!(denied(&forge), ImportIssue::Verdict);
}

#[test]
fn replay_class_must_match_the_run_origin_and_expectation() {
    let mut forge = Forger::new();
    forge.expected(|expected| {
        expected.replay = ExpectedReplay::SnapshotBacked {
            original_execution_ref: super::fixture::EXECUTION_REF.into(),
            replay_class: super::super::ReplayClass::SnapshotBackedReproduced,
        };
    });
    assert_eq!(denied(&forge), ImportIssue::Replay);
    let mut forge = Forger::new();
    forge.inputs.replay_verdict = Some("{}".into());
    assert_eq!(denied(&forge), ImportIssue::Replay);
}

#[test]
fn original_boot_expectation_with_an_extra_key_is_denied() {
    let mut forge = Forger::new();
    let mut expected: serde_json::Value = serde_json::from_str(&forge.inputs.expected).unwrap();
    expected["replay"]["replay_class"] = "no_bug_found".into();
    forge.inputs.expected = expected.to_string();
    assert_eq!(denied(&forge), ImportIssue::Decode);
}

// r[verify molten.testing.chaoscontrol_smr_claim_boundary]
#[test]
fn promotion_beyond_bounded_guest_observations_is_denied() {
    for claim in [
        "release-eligibility",
        "production-slo",
        "authority",
        "bounded-instrumentation",
    ] {
        let mut forge = Forger::new();
        forge.expected(|expected| expected.claim = claim.into());
        assert_eq!(denied(&forge), ImportIssue::Claim, "{claim}");
    }
    let mut forge = Forger::new();
    forge.bundle(|bundle| bundle.claim = "production-slo".into());
    assert_eq!(denied(&forge), ImportIssue::Claim);
    let mut forge = Forger::new();
    forge.bundle(|bundle| bundle.non_claims.retain(|claim| claim != "release-eligibility"));
    assert_eq!(denied(&forge), ImportIssue::Claim);
    let mut forge = Forger::new();
    forge.bundle(|bundle| {
        bundle.evidence_class = chaoscontrol_smr::observation::guest::EvidenceClass::Instrumentation;
    });
    assert_eq!(denied(&forge), ImportIssue::Claim);
}

#[test]
fn unmeasured_members_run_bounds_and_fault_outcomes_are_denied() {
    let mut inputs = super::fixture::real_inputs();
    inputs
        .members
        .insert("drains".into(), inputs.members["drains"].replacen("\"dropped\": 0", "\"dropped\": 1", 1));
    assert_eq!(super::super::import(&inputs).unwrap_err(), ImportIssue::Artifact);
    let mut inputs = super::fixture::real_inputs();
    inputs.members.remove("fault-outcomes");
    assert_eq!(super::super::import(&inputs).unwrap_err(), ImportIssue::Artifact);
    let mut forge = Forger::new();
    forge.member("run-config", |config| config["seed"] = 43.into());
    assert_eq!(denied(&forge), ImportIssue::Run);
    let mut forge = Forger::new();
    forge.member("run-config", |config| config["process_faults_queued"] = 0.into());
    assert_eq!(denied(&forge), ImportIssue::Fault);
    let mut forge = Forger::new();
    forge.member("fault-outcomes", |outcomes| outcomes["counters"]["rejected"] = 1.into());
    assert_eq!(denied(&forge), ImportIssue::Fault);
}
