//! Intake regressions for majority-stop, guest VM reboot and power loss, and no-fault campaigns.

/// Fault-wave write completions between `fault.applied` and `heal`.
fn loss_window_write_completions(scenario: &mut super::super::fixture::Scenario) -> Vec<&mut serde_json::Value> {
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
    let mut scenario = super::super::fixture::Scenario::majority_stop();
    let completions = loss_window_write_completions(&mut scenario);
    assert!(!completions.is_empty(), "the fault wave writes during the loss");
    for complete in completions {
        let outcome = complete["outcome"].as_str();
        assert!(matches!(outcome, Some("fail" | "info")), "{complete}");
    }
    let campaign = scenario.campaign();
    let intake = super::super::convert(&campaign, &scenario.operator).expect("complete campaign");
    assert_eq!(intake.observed.faults[0].mechanism, "majority-stop");
    assert_eq!(intake.observed.faults[0].effect_ref, super::super::digest(&campaign.effects["stop-majority"]));
    let receipt = super::super::tests::import(&intake, &scenario.operator).expect("imported campaign");
    assert_eq!(receipt.status, "bounded-valid");
}

// r[verify molten.testing.live_reliability_evidence]
#[test]
fn retained_vm_outage_campaigns_import_as_bounded_evidence() {
    for (scenario, mechanism) in [
        (super::super::fixture::Scenario::vm_reboot(), "vm-reboot"),
        (super::super::fixture::Scenario::vm_power_loss(), "vm-power-loss"),
    ] {
        let intake = super::super::tests::convert(&scenario).expect("complete campaign");
        assert_eq!(intake.observed.faults[0].mechanism, mechanism);
        let receipt = super::super::tests::import(&intake, &scenario.operator).expect("imported campaign");
        assert_eq!(receipt.status, "bounded-valid", "{mechanism}");
    }
}

// r[verify molten.testing.live_reliability_evidence]
#[test]
fn no_fault_campaign_imports_without_fault_evidence() {
    let scenario = super::super::fixture::Scenario::no_fault();
    let campaign = scenario.campaign();
    assert!(campaign.effects.is_empty());
    let intake = super::super::convert(&campaign, &scenario.operator).expect("complete campaign");
    assert_eq!(intake.expected.fault.effect_ref, None);
    assert!(intake.observed.faults.is_empty());
    assert_eq!(intake.observed.recovery.len(), 3);
    let receipt = super::super::tests::import(&intake, &scenario.operator).expect("imported campaign");
    assert_eq!(receipt.status, "bounded-valid");
}

#[test]
fn no_fault_campaign_with_fault_evidence_is_refused() {
    let scenario = super::super::fixture::Scenario::no_fault();
    let mut campaign = scenario.campaign();
    let restart = super::super::fixture::Scenario::restart();
    campaign
        .effects
        .insert("restart-leader".into(), restart.campaign().effects["restart-leader"].clone());
    assert_eq!(super::super::convert(&campaign, &scenario.operator).err(), Some(super::super::Issue::FaultCount));
    let mut scenario = super::super::fixture::Scenario::no_fault();
    scenario.rail["faults"] = restart.rail["faults"].clone();
    assert_eq!(super::super::tests::convert(&scenario).err(), Some(super::super::Issue::FaultCount));
    let stages = [
        serde_json::json!({"kind":"fault","fault_attempt_id":"restart-leader","phase":"selected",
            "effect_record_ref":null,"controller_time_ns":101_000_000}),
        serde_json::json!({"kind":"lifecycle","phase":"heal","controller_time_ns":101_000_000}),
        serde_json::json!({"kind":"lifecycle","phase":"recovery","controller_time_ns":101_000_000}),
    ];
    for stage in stages {
        let mut scenario = super::super::fixture::Scenario::no_fault();
        scenario.events.insert(8, stage.clone());
        assert_eq!(super::super::tests::convert(&scenario).err(), Some(super::super::Issue::FaultPolicy), "{stage}");
    }
}

fn vm_outage_scenarios() -> [super::super::fixture::Scenario; 2] {
    [
        super::super::fixture::Scenario::vm_reboot(),
        super::super::fixture::Scenario::vm_power_loss(),
    ]
}

#[test]
fn vm_outage_without_a_changed_boot_id_is_refused() {
    for mut scenario in vm_outage_scenarios() {
        let before = scenario.effect["nodes"][0]["before_boot_id"].clone();
        scenario.effect["nodes"][0]["after_boot_id"] = before;
        assert_eq!(super::super::tests::convert(&scenario).err(), Some(super::super::Issue::EffectRecord));
    }
    for mut scenario in vm_outage_scenarios() {
        scenario.effect["nodes"][0].as_object_mut().expect("node").remove("after_boot_id");
        assert_eq!(super::super::tests::convert(&scenario).err(), Some(super::super::Issue::EffectRecord));
    }
    for mut scenario in vm_outage_scenarios() {
        scenario.effect["nodes"][0]["restarted_pid"] = serde_json::Value::Null;
        assert_eq!(super::super::tests::convert(&scenario).err(), Some(super::super::Issue::EffectRecord));
    }
}

#[test]
fn vm_outage_bound_to_another_kind_or_node_is_refused() {
    let mut scenario = super::super::fixture::Scenario::vm_power_loss();
    scenario.operator.fault.fault = crate::live_reliability::fault::Mechanism::VmReboot {
        endpoint: super::super::fixture::endpoint("192.168.1.2"),
        down_ms: 500,
    };
    assert_eq!(super::super::tests::convert(&scenario).err(), Some(super::super::Issue::FaultPolicy));
    for mut scenario in vm_outage_scenarios() {
        scenario.effect["nodes"][0]["node"] = serde_json::json!("node-c");
        assert_eq!(super::super::tests::convert(&scenario).err(), Some(super::super::Issue::EffectSides));
    }
}

#[test]
fn majority_stop_nodes_other_than_the_policy_are_refused() {
    let mut scenario = super::super::fixture::Scenario::majority_stop();
    scenario.effect["nodes"][1]["node"] = serde_json::json!("node-c");
    assert_eq!(super::super::tests::convert(&scenario).err(), Some(super::super::Issue::EffectSides));
    let mut scenario = super::super::fixture::Scenario::majority_stop();
    scenario.operator.fault.fault = crate::live_reliability::fault::Mechanism::MajorityStop {
        endpoints: vec![
            super::super::fixture::endpoint("192.168.1.1"),
            super::super::fixture::endpoint("192.168.1.3"),
        ],
        down_ms: 500,
    };
    assert_eq!(super::super::tests::convert(&scenario).err(), Some(super::super::Issue::EffectSides));
    let mut scenario = super::super::fixture::Scenario::majority_stop();
    scenario.effect["nodes"][1]["restarted_pid"] = serde_json::json!(924);
    assert_eq!(super::super::tests::convert(&scenario).err(), Some(super::super::Issue::EffectRecord));
}

#[test]
fn acknowledged_write_inside_the_loss_window_is_refused() {
    let mut scenario = super::super::fixture::Scenario::majority_stop();
    for complete in loss_window_write_completions(&mut scenario) {
        complete["outcome"] = serde_json::json!("ok");
    }
    let intake = super::super::tests::convert(&scenario).expect("intake does not judge outcomes");
    let refused = super::super::tests::import(&intake, &scenario.operator).err();
    assert_eq!(refused, Some(crate::live_reliability::evidence::Issue::Fault));
}

#[test]
fn majority_stop_policy_without_a_strict_surviving_majority_is_refused() {
    let all = ["192.168.1.1", "192.168.1.2", "192.168.1.3"].map(super::super::fixture::endpoint);
    for stopped in [&all[..], &all[..1]] {
        let mut scenario = super::super::fixture::Scenario::majority_stop();
        scenario.operator.fault.fault = crate::live_reliability::fault::Mechanism::MajorityStop {
            endpoints: stopped.to_vec(),
            down_ms: 500,
        };
        let endpoints = all.iter().cloned().collect();
        let admitted = crate::live_reliability::fault::admit(&scenario.operator.fault, &endpoints);
        assert_eq!(admitted, Err(crate::live_reliability::fault::Issue::InvalidMajoritySet));
        assert_eq!(super::super::tests::convert(&scenario).err(), Some(super::super::Issue::FaultPolicy));
    }
}

// r[verify molten.testing.live_disk_loss_evidence]
#[test]
fn retained_disk_loss_campaign_imports_as_disk_loss_evidence() {
    let scenario = super::super::fixture::Scenario::disk_loss();
    let intake = super::super::tests::convert(&scenario).expect("complete campaign");
    assert_eq!(intake.observed.faults[0].mechanism, "disk-loss");
    let receipt = super::super::tests::import(&intake, &scenario.operator).expect("imported campaign");
    assert_eq!(receipt.status, "bounded-valid");
}

// r[verify molten.testing.live_disk_loss_evidence]
#[test]
fn disk_loss_without_an_observed_wipe_or_rebuild_is_refused() {
    let unobserved: [(&str, serde_json::Value); 9] = [
        ("wipe", serde_json::Value::Null),
        ("wipe/absent", false.into()),
        ("wipe/removed", serde_json::json!(["/var/lib/molten/ledger/coordination/snapshots"])),
        ("wipe/paths", serde_json::json!(["/var/lib/molten/ledger/coordination/fabric-durability.redb"])),
        (
            "wipe/paths",
            serde_json::json!([
                "/var/lib/molten/ledger/coordination/fabric-durability.redb",
                "/srv/molten/ledger/coordination/snapshots"
            ]),
        ),
        (
            "wipe/removed",
            serde_json::json!([
                "/var/lib/molten/ledger/coordination/fabric-durability.redb",
                "/var/lib/molten/ledger/coordination/snapshots",
                "/var/lib/molten/startup-receipt.preserves"
            ]),
        ),
        ("rebuild", serde_json::Value::Null),
        ("rebuild/entered", false.into()),
        ("rebuild/finished", false.into()),
    ];
    for (pointer, value) in unobserved {
        let mut scenario = super::super::fixture::Scenario::disk_loss();
        *scenario.effect["nodes"][0].pointer_mut(&format!("/{pointer}")).expect(pointer) = value.clone();
        let refused = super::super::tests::convert(&scenario).err();
        assert_eq!(refused, Some(super::super::Issue::EffectRecord), "{pointer} = {value}");
    }
    let mut restarted = super::super::fixture::Scenario::disk_loss();
    restarted.effect["nodes"][0]["restarted_pid"] = serde_json::json!(923);
    assert_eq!(super::super::tests::convert(&restarted).err(), Some(super::super::Issue::EffectRecord));
}

// r[verify molten.testing.live_disk_loss_evidence]
#[test]
fn a_wipe_is_disk_loss_evidence_only_under_the_disk_loss_policy() {
    let mut restart = super::super::fixture::Scenario::restart();
    let wipe = super::super::fixture::Scenario::disk_loss().effect["nodes"][0]["wipe"].clone();
    restart.effect["nodes"][0]["wipe"] = wipe;
    assert_eq!(super::super::tests::convert(&restart).err(), Some(super::super::Issue::EffectRecord));
    let mut relabelled = super::super::fixture::Scenario::disk_loss();
    relabelled.operator.fault.fault = crate::live_reliability::fault::Mechanism::ProcessRestart {
        endpoint: super::super::fixture::endpoint("192.168.1.2"),
        down_ms: 500,
        snapshot_catch_up: false,
    };
    assert_eq!(super::super::tests::convert(&relabelled).err(), Some(super::super::Issue::FaultPolicy));
}

// r[verify molten.testing.live_disk_loss_evidence]
#[test]
fn disk_loss_binds_the_admitted_state_root_and_both_pids() {
    // A whole namespace, but under another state root than the member's admitted one.
    let elsewhere = crate::live_reliability::campaign::faults::raft_namespace("/srv/molten");
    let mut moved = super::super::fixture::Scenario::disk_loss();
    moved.effect["nodes"][0]["wipe"] = serde_json::json!({"paths":elsewhere,"removed":elsewhere,"absent":true});
    assert_eq!(super::super::tests::convert(&moved).err(), Some(super::super::Issue::EffectRecord));
    for (field, value) in [
        ("before_pid", serde_json::Value::Null),
        ("before_pid", 0.into()),
        ("restarted_pid", 0.into()),
    ] {
        let mut scenario = super::super::fixture::Scenario::disk_loss();
        scenario.effect["nodes"][0][field] = value.clone();
        assert_eq!(
            super::super::tests::convert(&scenario).err(),
            Some(super::super::Issue::EffectRecord),
            "{field} = {value}"
        );
    }
    let mut refused = super::super::fixture::Scenario::disk_loss();
    refused.effect["nodes"][0]["wipe"]["refusal"] = "ssh-destination-is-not-the-member".into();
    assert_eq!(super::super::tests::convert(&refused).err(), Some(super::super::Issue::EffectRecord));
}

// r[verify molten.testing.live_disk_loss_evidence]
#[test]
fn import_judges_a_disk_loss_by_its_loaded_effect_record() {
    let scenario = super::super::fixture::Scenario::disk_loss();
    let intake = super::super::tests::convert(&scenario).expect("complete campaign");
    let record = intake.observed.faults[0].effect_record.clone().expect("the record travels with the observation");
    let mut unloaded = super::super::tests::convert(&scenario).expect("complete campaign");
    unloaded.observed.faults[0].effect_record = None;
    let refused = Some(crate::live_reliability::evidence::Issue::Fault);
    assert_eq!(super::super::tests::import(&unloaded, &scenario.operator).err(), refused, "a label is not a record");
    let mut altered = super::super::tests::convert(&scenario).expect("complete campaign");
    altered.observed.faults[0].effect_record = Some(format!("{record}\n"));
    assert_eq!(
        super::super::tests::import(&altered, &scenario.operator).err(),
        refused,
        "the record must be the bound one"
    );
    let mut restart = super::super::fixture::Scenario::restart();
    let mut relabelled = super::super::tests::convert(&restart).expect("complete restart");
    let lost = crate::live_reliability::fault::Mechanism::DiskLoss {
        endpoint: super::super::fixture::endpoint("192.168.1.1"),
        down_ms: 500,
    };
    relabelled.observed.faults[0].mechanism = "disk-loss".into();
    relabelled.expected.fault.profile.fault = lost.clone();
    restart.operator.fault.fault = lost;
    assert_eq!(super::super::tests::import(&relabelled, &restart.operator).err(), refused, "a relabelled restart");
}
