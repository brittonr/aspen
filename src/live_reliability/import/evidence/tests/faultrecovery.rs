// Fault-stage, final-read, and recovery bounds regressions.

#[test]
fn missing_endpoint_stalled_recovery_and_contradictory_final_read_block_valid() {
    let (mut expected, mut evidence) = super::support::fixture();
    let saved = evidence.recovery.pop().expect("endpoint");
    assert_eq!(super::super::import(&expected, &evidence).err(), Some(super::super::Issue::Recovery));
    evidence.recovery.push(saved);
    evidence.recovery[0].stable_membership = false;
    assert_eq!(super::super::import(&expected, &evidence).err(), Some(super::super::Issue::Recovery));
    evidence.recovery[0].stable_membership = true;
    evidence.recovery[0].elapsed_ms = 1001;
    assert_eq!(super::super::import(&expected, &evidence).err(), Some(super::super::Issue::Recovery));
    evidence.recovery[0].elapsed_ms = 0;
    let original = evidence.recovery[1].value.clone();
    let alternate = if original == serde_json::json!({"type":"integer","value":1}) {
        2
    } else {
        1
    };
    evidence.recovery[0].value = serde_json::json!({"type":"integer","value":alternate});
    let attempt = evidence.recovery[0].attempt_id.clone();
    let completion = evidence.history["events"]
        .as_array_mut()
        .expect("events")
        .iter_mut()
        .find(|e| e["kind"] == "complete" && e["attempt_id"] == attempt)
        .expect("completion");
    completion["output"] = evidence.recovery[0].value.clone();
    evidence.report["history_id"] = serde_json::json!(
        crate::live_reliability::checker::semantic_history_id(
            &serde_json::from_value(evidence.history.clone()).expect("history")
        )
        .expect("id")
    );
    expected.checked = super::support::checked(&evidence);
    assert_eq!(super::super::import(&expected, &evidence).err(), Some(super::super::Issue::Recovery));
}

#[test]
fn independently_selected_stability_and_final_read_deadlines_are_enforced() {
    let (mut expected, mut evidence) = super::support::fixture();
    assert_eq!(super::super::import(&expected, &evidence).expect("in-bound observation").status, "bounded-valid");
    expected.fault.profile.stable_membership_ms = 2;
    assert_eq!(super::super::import(&expected, &evidence).err(), Some(super::super::Issue::Recovery));
    expected.fault.profile.stable_membership_ms = 1;

    let events = evidence.history["events"].as_array_mut().expect("events");
    for event in &mut events[3..] {
        let time = event["controller_time_ns"].as_u64().expect("controller time");
        event["controller_time_ns"] = serde_json::json!(time + 2_000_000);
    }
    for read in &mut evidence.recovery {
        read.elapsed_ms = 2;
    }
    evidence.report["history_id"] = serde_json::json!(
        crate::live_reliability::checker::semantic_history_id(
            &serde_json::from_value(evidence.history.clone()).expect("history")
        )
        .expect("id")
    );
    expected.checked = super::support::checked(&evidence);
    expected.fault.profile.final_read_deadline_ms = 3;
    assert_eq!(super::super::import(&expected, &evidence).expect("in-bound deadline").status, "bounded-valid");
    expected.fault.profile.final_read_deadline_ms = 2;
    assert_eq!(super::super::import(&expected, &evidence).err(), Some(super::super::Issue::Recovery));
}

#[test]
fn selected_fault_without_observed_effect_and_teardown_gap_are_rejected() {
    let (mut expected, mut evidence) = super::support::fixture();
    let effect = super::support::reference("effect");
    expected.fault.profile.fault = crate::live_reliability::fault::Mechanism::ProcessRestart {
        endpoint: expected.admitted.profile().endpoints[0].clone(),
        down_ms: 1,
        snapshot_catch_up: false,
    };
    expected.fault.effect_ref = Some(effect.clone());
    assert_eq!(super::super::import(&expected, &evidence).err(), Some(super::super::Issue::Fault));
    evidence.faults.push(super::super::FaultObservation {
        id: "restart".into(),
        mechanism: "process-restart".into(),
        selected: 0,
        applied: 1,
        observed: 2,
        healed: 3,
        recovered: 4,
        effect_ref: effect,
        effect_record: None,
    });
    assert_eq!(super::super::import(&expected, &evidence).err(), Some(super::super::Issue::Fault));
    evidence.faults.clear();
    expected.fault = super::support::no_fault();
    evidence.teardown = false;
    assert_eq!(super::super::import(&expected, &evidence).err(), Some(super::super::Issue::Teardown));
}

#[test]
fn observed_partition_heal_and_recovery_remain_bounded_observations() {
    let (mut expected, mut evidence) = super::support::fixture();
    let effect = super::support::reference("effect");
    expected.fault.profile.fault = crate::live_reliability::fault::Mechanism::TemporaryPartition {
        left: expected.endpoints.iter().take(1).cloned().collect(),
        right: expected.endpoints.iter().skip(1).cloned().collect(),
        duration_ms: 1,
    };
    expected.fault.effect_ref = Some(effect.clone());
    let mut events: Vec<_> = ["selected", "applied", "observed"]
        .iter()
        .map(|phase| {
            serde_json::json!({"kind":"fault","fault_attempt_id":"partition","phase":phase,
            "effect_record_ref":if *phase == "selected" { None } else { Some(effect.clone()) },
            "event_index":0,"controller_time_ns":0})
        })
        .collect();
    for phase in ["heal", "recovery"] {
        events.push(serde_json::json!({"kind":"lifecycle","phase":phase,"event_index":0,"controller_time_ns":0}));
    }
    events.extend(evidence.history["events"].as_array().expect("events").iter().cloned());
    for (index, event) in events.iter_mut().enumerate() {
        event["event_index"] = serde_json::json!(index);
        let nanos = if index < 5 {
            index as u64 * 1_000_000
        } else {
            5_000_000 + event["controller_time_ns"].as_u64().expect("controller time")
        };
        event["controller_time_ns"] = serde_json::json!(nanos);
    }
    evidence.history["events"] = serde_json::json!(events);
    evidence.history["completeness"]["applied_faults"] = serde_json::json!(1);
    evidence.history["completeness"]["observed_faults"] = serde_json::json!(1);
    evidence.report["completeness"] = evidence.history["completeness"].clone();
    evidence.report["history_id"] = serde_json::json!(
        crate::live_reliability::checker::semantic_history_id(
            &serde_json::from_value(evidence.history.clone()).expect("history")
        )
        .expect("id")
    );
    evidence.faults.push(super::super::FaultObservation {
        id: "partition".into(),
        mechanism: "temporary-partition".into(),
        selected: 0,
        applied: 1,
        observed: 2,
        healed: 3,
        recovered: 4,
        effect_ref: effect,
        effect_record: None,
    });
    for read in &mut evidence.recovery {
        read.ready_event += 5;
        read.stable_membership_event += 5;
    }
    expected.checked = super::support::checked(&evidence);
    assert_eq!(super::super::import(&expected, &evidence).expect("recovered partition").status, "bounded-valid");
    let admitted = expected.fault.clone();
    expected.fault = super::support::no_fault();
    assert_eq!(super::super::import(&expected, &evidence).err(), Some(super::super::Issue::Fault));
    expected.fault = admitted.clone();
    expected.fault.effect_ref = Some(super::support::reference("another-provider-effect"));
    assert_eq!(super::super::import(&expected, &evidence).err(), Some(super::super::Issue::Fault));
    expected.fault = admitted.clone();
    expected.fault.profile.heal_deadline_ms = 1;
    assert_eq!(super::super::import(&expected, &evidence).err(), Some(super::super::Issue::Fault));
    expected.fault = admitted;
    evidence.non_claims.remove("release");
    assert_eq!(super::super::import(&expected, &evidence).err(), Some(super::super::Issue::Claim));
}

/// A majority stop around the shared run's two writes: `before_stop` write events precede the
/// fault stages and complete `ok`; the rest complete `inside_outcome` before heal (index 7).
fn quorum_loss_fixture(before_stop: usize, inside_outcome: &str) -> (super::super::Expected, super::super::Observed) {
    let (mut expected, mut evidence) = super::support::fixture();
    let effect = super::support::reference("effect");
    let original = evidence.history["events"].as_array().expect("events").clone();
    let (samples, operations) = original.split_at(3);
    let (writes, rest) = operations.split_at(4);
    assert_eq!(writes.iter().filter(|event| event["input"]["function"] == "write").count(), 2);
    let stage = |phase: &str| {
        serde_json::json!({"kind":"fault","fault_attempt_id":"majority","phase":phase,
        "effect_record_ref":if phase == "selected" { None } else { Some(effect.clone()) }})
    };
    let mut events = writes[..before_stop].to_vec();
    events.extend(["selected", "applied", "observed"].map(stage));
    events.extend(writes[before_stop..].iter().cloned());
    events.extend(["heal", "recovery"].map(|phase| serde_json::json!({"kind":"lifecycle","phase":phase})));
    events.extend(samples.iter().chain(rest).cloned());
    for (index, event) in events.iter_mut().enumerate() {
        if index < 7 && event["kind"] == "complete" {
            event["outcome"] = serde_json::json!(if index < before_stop { "ok" } else { inside_outcome });
        }
        event["event_index"] = serde_json::json!(index);
        event["controller_time_ns"] = serde_json::json!(index as u64 * 1_000_000);
    }
    evidence.history["events"] = serde_json::json!(events);
    evidence.history["completeness"]["applied_faults"] = serde_json::json!(1);
    evidence.history["completeness"]["observed_faults"] = serde_json::json!(1);
    evidence.report["completeness"] = evidence.history["completeness"].clone();
    evidence.report["history_id"] = serde_json::json!(
        crate::live_reliability::checker::semantic_history_id(
            &serde_json::from_value(evidence.history.clone()).expect("history")
        )
        .expect("id")
    );
    let stop = before_stop as u64;
    evidence.faults.push(super::super::FaultObservation {
        id: "majority".into(),
        mechanism: "majority-stop".into(),
        selected: stop,
        applied: stop + 1,
        observed: stop + 2,
        healed: 7,
        recovered: 8,
        effect_ref: effect.clone(),
        effect_record: None,
    });
    for read in &mut evidence.recovery {
        read.ready_event += 9;
        read.stable_membership_event += 9;
        let complete = events.iter().position(|e| e["kind"] == "complete" && e["attempt_id"] == read.attempt_id);
        read.elapsed_ms = complete.expect("final read") as u64 - read.ready_event;
    }
    expected.fault.profile = crate::live_reliability::fault::Profile {
        fault: crate::live_reliability::fault::Mechanism::MajorityStop {
            endpoints: expected.endpoints.iter().take(2).cloned().collect(),
            down_ms: 1,
        },
        heal_deadline_ms: 100,
        recovery_deadline_ms: 100,
        stable_membership_ms: 1,
        final_read_deadline_ms: 100,
    };
    expected.fault.effect_ref = Some(effect);
    expected.checked = super::support::checked(&evidence);
    debug_assert_eq!(evidence.faults.len(), 1);
    (expected, evidence)
}

// r[verify molten.testing.live_reliability_evidence]
#[test]
fn majority_stop_requires_unacknowledged_writes_during_the_loss() {
    let (expected, evidence) = quorum_loss_fixture(0, "fail");
    assert_eq!(super::super::import(&expected, &evidence).expect("quorum lost").status, "bounded-valid");
    let (expected, evidence) = quorum_loss_fixture(2, "fail");
    assert_eq!(super::super::import(&expected, &evidence).expect("write before stop").status, "bounded-valid");
    let (expected, evidence) = quorum_loss_fixture(0, "ok");
    assert_eq!(super::super::import(&expected, &evidence).err(), Some(super::super::Issue::Fault));
    let (expected, evidence) = quorum_loss_fixture(4, "fail");
    assert_eq!(super::super::import(&expected, &evidence).err(), Some(super::super::Issue::Fault));
}

#[test]
fn quorum_loss_is_required_of_majority_stop_only() {
    let (mut expected, mut evidence) = quorum_loss_fixture(0, "ok");
    let endpoint = expected.endpoints.iter().next().cloned().expect("endpoint");
    expected.fault.profile.fault = crate::live_reliability::fault::Mechanism::ProcessRestart {
        endpoint,
        down_ms: 1,
        snapshot_catch_up: false,
    };
    evidence.faults[0].mechanism = "process-restart".into();
    assert_eq!(super::super::import(&expected, &evidence).expect("restart").status, "bounded-valid");
}
