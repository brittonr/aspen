//! Intake regressions for majority-stop, guest VM reboot and power loss, and no-fault campaigns.

/// Fault-wave write completions between `fault.applied` and `heal`.
fn loss_window_write_completions(scenario: &mut super::fixture::Scenario) -> Vec<&mut serde_json::Value> {
    let position = |kind: &str, phase: &str| {
        scenario
            .events
            .iter()
            .position(|event| event["kind"] == kind && event["phase"] == phase)
            .expect(phase)
    };
    let window = position("fault", "applied")..position("lifecycle", "heal");
    let writes: Vec<serde_json::Value> = scenario.events[window.clone()]
        .iter()
        .filter(|event| event["kind"] == "invoke" && event["input"]["function"] == "write")
        .map(|event| event["attempt_id"].clone())
        .collect();
    scenario.events[window]
        .iter_mut()
        .filter(|event| event["kind"] == "complete" && writes.contains(&event["attempt_id"]))
        .collect()
}

// r[verify molten.testing.live_reliability_evidence]
#[test]
fn retained_majority_stop_campaign_imports_as_bounded_evidence() {
    let mut scenario = super::fixture::Scenario::majority_stop();
    let completions = loss_window_write_completions(&mut scenario);
    assert!(!completions.is_empty(), "the fault wave writes during the loss");
    for complete in completions {
        let outcome = complete["outcome"].as_str();
        assert!(matches!(outcome, Some("fail" | "info")), "{complete}");
    }
    let campaign = scenario.campaign();
    let intake = super::convert(&campaign, &scenario.operator).expect("complete campaign");
    assert_eq!(intake.observed.faults[0].mechanism, "majority-stop");
    assert_eq!(intake.observed.faults[0].effect_ref, super::digest(&campaign.effects["stop-majority"]));
    let receipt = super::tests::import(&intake, &scenario.operator).expect("imported campaign");
    assert_eq!(receipt.status, "bounded-valid");
}

// r[verify molten.testing.live_reliability_evidence]
#[test]
fn retained_vm_outage_campaigns_import_as_bounded_evidence() {
    for (scenario, mechanism) in [
        (super::fixture::Scenario::vm_reboot(), "vm-reboot"),
        (super::fixture::Scenario::vm_power_loss(), "vm-power-loss"),
    ] {
        let intake = super::tests::convert(&scenario).expect("complete campaign");
        assert_eq!(intake.observed.faults[0].mechanism, mechanism);
        let receipt = super::tests::import(&intake, &scenario.operator).expect("imported campaign");
        assert_eq!(receipt.status, "bounded-valid", "{mechanism}");
    }
}

// r[verify molten.testing.live_reliability_evidence]
#[test]
fn no_fault_campaign_imports_without_fault_evidence() {
    let scenario = super::fixture::Scenario::no_fault();
    let campaign = scenario.campaign();
    assert!(campaign.effects.is_empty());
    let intake = super::convert(&campaign, &scenario.operator).expect("complete campaign");
    assert_eq!(intake.expected.fault.effect_ref, None);
    assert!(intake.observed.faults.is_empty());
    assert_eq!(intake.observed.recovery.len(), 3);
    let receipt = super::tests::import(&intake, &scenario.operator).expect("imported campaign");
    assert_eq!(receipt.status, "bounded-valid");
}

#[test]
fn no_fault_campaign_with_fault_evidence_is_refused() {
    let scenario = super::fixture::Scenario::no_fault();
    let mut campaign = scenario.campaign();
    let restart = super::fixture::Scenario::restart();
    campaign
        .effects
        .insert("restart-leader".into(), restart.campaign().effects["restart-leader"].clone());
    assert_eq!(super::convert(&campaign, &scenario.operator).err(), Some(super::Issue::FaultCount));
    let mut scenario = super::fixture::Scenario::no_fault();
    scenario.rail["faults"] = restart.rail["faults"].clone();
    assert_eq!(super::tests::convert(&scenario).err(), Some(super::Issue::FaultCount));
    let stages = [
        serde_json::json!({"kind":"fault","fault_attempt_id":"restart-leader","phase":"selected",
            "effect_record_ref":null,"controller_time_ns":101_000_000}),
        serde_json::json!({"kind":"lifecycle","phase":"heal","controller_time_ns":101_000_000}),
        serde_json::json!({"kind":"lifecycle","phase":"recovery","controller_time_ns":101_000_000}),
    ];
    for stage in stages {
        let mut scenario = super::fixture::Scenario::no_fault();
        scenario.events.insert(8, stage.clone());
        assert_eq!(super::tests::convert(&scenario).err(), Some(super::Issue::FaultPolicy), "{stage}");
    }
}

fn vm_outage_scenarios() -> [super::fixture::Scenario; 2] {
    [
        super::fixture::Scenario::vm_reboot(),
        super::fixture::Scenario::vm_power_loss(),
    ]
}

#[test]
fn vm_outage_without_a_changed_boot_id_is_refused() {
    for mut scenario in vm_outage_scenarios() {
        let before = scenario.effect["nodes"][0]["before_boot_id"].clone();
        scenario.effect["nodes"][0]["after_boot_id"] = before;
        assert_eq!(super::tests::convert(&scenario).err(), Some(super::Issue::EffectRecord));
    }
    for mut scenario in vm_outage_scenarios() {
        scenario.effect["nodes"][0].as_object_mut().expect("node").remove("after_boot_id");
        assert_eq!(super::tests::convert(&scenario).err(), Some(super::Issue::EffectRecord));
    }
    for mut scenario in vm_outage_scenarios() {
        scenario.effect["nodes"][0]["restarted_pid"] = serde_json::Value::Null;
        assert_eq!(super::tests::convert(&scenario).err(), Some(super::Issue::EffectRecord));
    }
}

#[test]
fn vm_outage_bound_to_another_kind_or_node_is_refused() {
    let mut scenario = super::fixture::Scenario::vm_power_loss();
    scenario.operator.fault.fault = crate::live_reliability::fault::Mechanism::VmReboot {
        endpoint: super::fixture::endpoint("192.168.1.2"),
        down_ms: 500,
    };
    assert_eq!(super::tests::convert(&scenario).err(), Some(super::Issue::FaultPolicy));
    for mut scenario in vm_outage_scenarios() {
        scenario.effect["nodes"][0]["node"] = serde_json::json!("node-c");
        assert_eq!(super::tests::convert(&scenario).err(), Some(super::Issue::EffectSides));
    }
}

#[test]
fn majority_stop_nodes_other_than_the_policy_are_refused() {
    let mut scenario = super::fixture::Scenario::majority_stop();
    scenario.effect["nodes"][1]["node"] = serde_json::json!("node-c");
    assert_eq!(super::tests::convert(&scenario).err(), Some(super::Issue::EffectSides));
    let mut scenario = super::fixture::Scenario::majority_stop();
    scenario.operator.fault.fault = crate::live_reliability::fault::Mechanism::MajorityStop {
        endpoints: vec![
            super::fixture::endpoint("192.168.1.1"),
            super::fixture::endpoint("192.168.1.3"),
        ],
        down_ms: 500,
    };
    assert_eq!(super::tests::convert(&scenario).err(), Some(super::Issue::EffectSides));
    let mut scenario = super::fixture::Scenario::majority_stop();
    scenario.effect["nodes"][1]["restarted_pid"] = serde_json::json!(924);
    assert_eq!(super::tests::convert(&scenario).err(), Some(super::Issue::EffectRecord));
}

#[test]
fn acknowledged_write_inside_the_loss_window_is_refused() {
    let mut scenario = super::fixture::Scenario::majority_stop();
    for complete in loss_window_write_completions(&mut scenario) {
        complete["outcome"] = serde_json::json!("ok");
    }
    let intake = super::tests::convert(&scenario).expect("intake does not judge outcomes");
    let refused = super::tests::import(&intake, &scenario.operator).err();
    assert_eq!(refused, Some(crate::live_reliability::evidence::Issue::Fault));
}

#[test]
fn majority_stop_policy_without_a_strict_surviving_majority_is_refused() {
    let all = ["192.168.1.1", "192.168.1.2", "192.168.1.3"].map(super::fixture::endpoint);
    for stopped in [&all[..], &all[..1]] {
        let mut scenario = super::fixture::Scenario::majority_stop();
        scenario.operator.fault.fault = crate::live_reliability::fault::Mechanism::MajorityStop {
            endpoints: stopped.to_vec(),
            down_ms: 500,
        };
        let endpoints = all.iter().cloned().collect();
        let admitted = crate::live_reliability::fault::admit(&scenario.operator.fault, &endpoints);
        assert_eq!(admitted, Err(crate::live_reliability::fault::Issue::InvalidMajoritySet));
        assert_eq!(super::tests::convert(&scenario).err(), Some(super::Issue::FaultPolicy));
    }
}
