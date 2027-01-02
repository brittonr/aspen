//! Intake regressions over a synthetic campaign in the retained OnixOS shapes. Positive cases go
//! through `evidence::import` with an in-memory checked report; no checker executable is mocked.

/// Re-reads both documents through JSON exactly as `molten reliability import` would.
pub(super) fn import(
    intake: &super::Conversion,
    operator: &super::Operator,
) -> Result<crate::live_reliability::evidence::ExternalReceipt, crate::live_reliability::evidence::Issue> {
    let expected = serde_json::to_value(&intake.expected).expect("expected json");
    let fields: std::collections::BTreeSet<&str> =
        expected.as_object().expect("expected object").keys().map(String::as_str).collect();
    let importer_fields = [
        "endpoints",
        "fault",
        "identities",
        "max_events",
        "max_recovery_ms",
        "max_witness_bytes",
        "plan",
        "profile",
        "readiness",
    ];
    assert_eq!(fields, importer_fields.into());
    let observed: crate::live_reliability::evidence::Observed =
        serde_json::from_value(serde_json::to_value(&intake.observed).expect("observed json")).expect("observed");
    let checked = crate::live_reliability::checker::CheckedReport {
        history_ref: crate::live_reliability::checker::canonical_ref(&observed.history).expect("history ref"),
        report_ref: crate::live_reliability::checker::canonical_ref(&observed.report).expect("report ref"),
        checker_ref: operator.checker.checker_ref.clone(),
        executable_blake3: operator.checker.executable_blake3.clone(),
        report: observed.report.clone(),
    };
    let expected = crate::live_reliability::evidence::Expected {
        admitted: crate::live_reliability::profile::admit(&field(&expected, "profile")).expect("admitted"),
        plan: field(&expected, "plan"),
        fault: field(&expected, "fault"),
        identities: field(&expected, "identities"),
        endpoints: field(&expected, "endpoints"),
        max_events: field(&expected, "max_events"),
        max_witness_bytes: field(&expected, "max_witness_bytes"),
        max_recovery_ms: field(&expected, "max_recovery_ms"),
        checked,
        reference_checked: None,
        readiness: field(&expected, "readiness"),
    };
    debug_assert_eq!(expected.endpoints.len(), observed.readiness.len());
    crate::live_reliability::evidence::import(&expected, &observed)
}

/// One field of the serialized expected document, decoded into whatever the importer declares.
fn field<T: serde::de::DeserializeOwned>(document: &serde_json::Value, name: &str) -> T {
    serde_json::from_value(document[name].clone()).expect(name)
}

pub(super) fn convert(scenario: &super::fixture::Scenario) -> Result<super::Conversion, super::Issue> {
    super::convert(&scenario.campaign(), &scenario.operator)
}

// r[verify molten.testing.live_reliability_evidence]
// r[verify molten.testing.live_reliability_intake]
// r[verify molten.testing.live_reliability_campaign_non_claims]
#[test]
fn retained_partition_campaign_imports_as_bounded_evidence() {
    let scenario = super::fixture::Scenario::partition();
    let campaign = scenario.campaign();
    let intake = super::convert(&campaign, &scenario.operator).expect("complete campaign");
    let [fault] = intake.observed.faults.as_slice() else {
        panic!("one fault")
    };
    assert_eq!(fault.mechanism, "temporary-partition");
    assert_eq!(fault.effect_ref, super::digest(&campaign.effects["partition-c"]));
    assert_eq!(intake.expected.fault.effect_ref.as_deref(), Some(fault.effect_ref.as_str()));
    assert_eq!(intake.observed.identities["cluster"], super::digest(&campaign.targets));
    assert_eq!(intake.observed.identities["source"], super::digest(&campaign.source_artifact));
    assert!(intake.observed.teardown);
    let boundary = [
        "multi-host",
        "wide-area-network",
        "persistent-cluster",
        "key-and-source-trust-custody",
    ];
    for claim in boundary.into_iter().chain(["production-admission"]) {
        assert!(intake.observed.non_claims.contains(claim), "{claim}");
    }
    let receipt = import(&intake, &scenario.operator).expect("imported campaign");
    assert_eq!(receipt.status, "bounded-valid");
}

// r[verify molten.testing.live_reliability_evidence]
#[test]
fn retained_restart_campaign_imports_as_bounded_evidence() {
    let scenario = super::fixture::Scenario::restart();
    let intake = convert(&scenario).expect("complete campaign");
    assert_eq!(intake.observed.faults[0].mechanism, "process-restart");
    assert_eq!(intake.observed.recovery.len(), 3);
    let receipt = import(&intake, &scenario.operator).expect("imported campaign");
    assert_eq!(receipt.status, "bounded-valid");
}

#[test]
fn missing_readiness_node_is_refused() {
    let mut scenario = super::fixture::Scenario::partition();
    scenario.readiness.remove("node-b");
    assert_eq!(convert(&scenario).err(), Some(super::Issue::Readiness));
    let mut scenario = super::fixture::Scenario::partition();
    scenario.readiness.get_mut("node-b").expect("node-b")["endpoint"] = serde_json::json!("192.168.1.1:7500");
    assert_eq!(convert(&scenario).err(), Some(super::Issue::Readiness));
}

#[test]
fn effect_sides_other_than_the_selected_policy_are_refused() {
    let mut scenario = super::fixture::Scenario::partition();
    scenario.operator.fault.fault = crate::live_reliability::fault::Mechanism::TemporaryPartition {
        left: vec!["192.168.1.1:7500".into()],
        right: vec!["192.168.1.2:7500".into(), "192.168.1.3:7500".into()],
        duration_ms: 500,
    };
    assert_eq!(convert(&scenario).err(), Some(super::Issue::EffectSides));
    let mut scenario = super::fixture::Scenario::partition();
    scenario.effect["nodes"][1]["rule"]["drop_addresses"] = serde_json::json!(["192.168.1.2"]);
    assert_eq!(convert(&scenario).err(), Some(super::Issue::EffectSides));
    let mut scenario = super::fixture::Scenario::restart();
    scenario.effect["nodes"][0]["node"] = serde_json::json!("node-b");
    assert_eq!(convert(&scenario).err(), Some(super::Issue::EffectSides));
}

#[test]
fn effect_record_that_is_unobserved_or_held_differently_is_refused() {
    let mut scenario = super::fixture::Scenario::partition();
    scenario.effect["nodes"][0]["dropped_packets"] = serde_json::json!(0);
    assert_eq!(convert(&scenario).err(), Some(super::Issue::EffectRecord));
    let mut scenario = super::fixture::Scenario::restart();
    scenario.effect["nodes"][0]["restarted_pid"] = serde_json::json!(923);
    assert_eq!(convert(&scenario).err(), Some(super::Issue::EffectRecord));
    let mut scenario = super::fixture::Scenario::restart();
    scenario.operator.fault.fault = crate::live_reliability::fault::Mechanism::ProcessRestart {
        endpoint: "192.168.1.1:7500".into(),
        down_ms: 400,
        snapshot_catch_up: false,
    };
    assert_eq!(convert(&scenario).err(), Some(super::Issue::EffectHold));
}

#[test]
fn effect_digest_other_than_the_history_reference_is_refused() {
    let scenario = super::fixture::Scenario::partition();
    let mut campaign = scenario.campaign();
    campaign.effects.get_mut("partition-c").expect("effect").push(b'\n');
    assert_eq!(super::convert(&campaign, &scenario.operator).err(), Some(super::Issue::EffectDigest));
}

#[test]
fn missing_final_read_is_refused() {
    let mut scenario = super::fixture::Scenario::partition();
    let teardown = scenario.events.pop().expect("teardown");
    scenario.events.truncate(scenario.events.len() - 2);
    scenario.events.push(teardown);
    assert_eq!(convert(&scenario).err(), Some(super::Issue::FinalRead));
}

// r[verify molten.testing.live_reliability_evidence]
#[test]
fn missing_teardown_event_is_not_a_completed_teardown() {
    let mut scenario = super::fixture::Scenario::partition();
    scenario.events.pop();
    let intake = convert(&scenario).expect("converted without terminal teardown");
    assert!(!intake.observed.teardown);
    assert_eq!(import(&intake, &scenario.operator).err(), Some(crate::live_reliability::evidence::Issue::Teardown));
}

// r[verify molten.testing.live_reliability_evidence]
#[test]
fn incomplete_runner_or_rail_teardown_is_not_a_completed_teardown() {
    let mut scenario = super::fixture::Scenario::partition();
    scenario.teardown["complete"] = serde_json::json!(false);
    let intake = convert(&scenario).expect("converted with incomplete VM teardown");
    assert!(!intake.observed.teardown);
    assert_eq!(import(&intake, &scenario.operator).err(), Some(crate::live_reliability::evidence::Issue::Teardown));
    let mut scenario = super::fixture::Scenario::partition();
    scenario.rail_receipt["facts"]["teardown_complete"] = serde_json::json!(false);
    assert!(!convert(&scenario).expect("converted with incomplete rail teardown").observed.teardown);
}

// r[verify molten.testing.live_reliability_intake]
#[test]
fn rail_protocol_violations_or_history_issues_are_refused() {
    assert!(convert(&super::fixture::Scenario::partition()).is_ok(), "empty rail facts convert");
    let violation = serde_json::json!([{"code": "adapter-false-definite-failure"}]);
    for (fact, value) in [
        ("protocol_violations", violation.clone()),
        ("history_issues", violation),
        ("protocol_violations", serde_json::Value::Null),
        ("history_issues", serde_json::Value::Null),
    ] {
        let mut scenario = super::fixture::Scenario::partition();
        scenario.rail_receipt["facts"][fact] = value;
        assert_eq!(convert(&scenario).err(), Some(super::Issue::RailViolations), "{fact}");
    }
}

#[test]
fn campaign_with_two_faults_is_refused() {
    let mut scenario = super::fixture::Scenario::partition();
    let second = super::fixture::Scenario::restart().rail["faults"][0].clone();
    scenario.rail["faults"].as_array_mut().expect("faults").push(second);
    assert_eq!(convert(&scenario).err(), Some(super::Issue::FaultCount));
    let scenario = super::fixture::Scenario::partition();
    let mut campaign = scenario.campaign();
    campaign.effects.insert(
        "restart-leader".into(),
        super::fixture::Scenario::restart().campaign().effects["restart-leader"].clone(),
    );
    assert_eq!(super::convert(&campaign, &scenario.operator).err(), Some(super::Issue::FaultCount));
}

#[test]
fn operator_identities_and_checker_pin_are_bound_to_the_campaign() {
    let mut scenario = super::fixture::Scenario::partition();
    scenario
        .operator
        .identities
        .insert("artifact".into(), super::fixture::reference("other executable"));
    assert_eq!(convert(&scenario).err(), Some(super::Issue::OperatorIdentity));
    let mut scenario = super::fixture::Scenario::partition();
    scenario.operator.identities.insert("profile".into(), super::fixture::reference("claimed profile"));
    assert_eq!(convert(&scenario).err(), Some(super::Issue::OperatorIdentity));
    let mut scenario = super::fixture::Scenario::partition();
    scenario.operator.checker.executable_blake3 = super::fixture::reference("unpinned checker image");
    assert_eq!(convert(&scenario).err(), Some(super::Issue::Checker));
}
