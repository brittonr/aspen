//! The snapshot catch-up restart holds its member down for the whole fault phase. Import admits
//! that disruption within the catch-up heal deadline, and only for the catch-up restart.

const NS_PER_MS: u64 = 1_000_000;
const COHORT: &str = include_str!("../../../../../config/live-reliability/cohort-campaign.ncl");
const CONTRACTS: &str = include_str!("../../../../../config/live-reliability/contracts.ncl");
const CATCH_UP_HEAL_DEADLINE_MS: u64 = molten_reliability_model_core::fault::MAX_CATCH_UP_HEAL_DEADLINE_MS;
/// The R5 cohort's catch-up run: the member stayed down from apply (37 s) to heal (657 s).
const R5_DISRUPTION_MS: u64 = 620_000;

fn issue(expected: &super::super::Expected, evidence: &super::super::Observed) -> Option<super::super::Issue> {
    super::super::import(expected, evidence).err()
}

#[derive(Clone, Copy)]
struct RestartSpec {
    is_snapshot_catch_up: bool,
    heal_deadline_ms: u64,
    disruption_ms: u64,
}

/// The catch-up workload's run with one restart of its first endpoint (`down_ms` 5 s) whose
/// apply-to-heal disruption lasts `spec.disruption_ms`, declared with `spec.heal_deadline_ms`.
fn restart_run(spec: RestartSpec) -> (super::super::Expected, super::super::Observed) {
    restart_run_over(super::support::catch_up_profile(), spec)
}

/// [`restart_run`] over `register`. The fault stages precede the shared run's operations, as in the
/// partition regression.
fn restart_run_over(
    register: crate::live_reliability::profile::Register,
    spec: RestartSpec,
) -> (super::super::Expected, super::super::Observed) {
    let (mut expected, mut evidence) = super::support::fixture_for(register);
    let effect = super::support::reference("effect");
    let stage = |phase: &str| {
        serde_json::json!({"kind":"fault","fault_attempt_id":"restart","phase":phase,
        "effect_record_ref":if phase == "selected" { None } else { Some(effect.clone()) }})
    };
    let mut events: Vec<serde_json::Value> = ["selected", "applied", "observed"].map(stage).into();
    events.extend(["heal", "recovery"].map(|phase| serde_json::json!({"kind":"lifecycle","phase":phase})));
    events.extend(evidence.history["events"].as_array().expect("events").iter().cloned());
    let healed_ns = (1 + spec.disruption_ms) * NS_PER_MS;
    for (index, event) in (0_u64..).zip(events.iter_mut()) {
        let nanos = match index {
            0..=2 => index * NS_PER_MS,
            3 | 4 => healed_ns + (index - 3) * NS_PER_MS,
            _ => healed_ns + 2 * NS_PER_MS + event["controller_time_ns"].as_u64().expect("controller time"),
        };
        event["event_index"] = serde_json::json!(index);
        event["controller_time_ns"] = serde_json::json!(nanos);
    }
    evidence.history["events"] = serde_json::json!(events);
    evidence.history["completeness"]["applied_faults"] = serde_json::json!(1);
    evidence.history["completeness"]["observed_faults"] = serde_json::json!(1);
    evidence.report["completeness"] = evidence.history["completeness"].clone();
    let history = serde_json::from_value(evidence.history.clone()).expect("history");
    let history_id = crate::live_reliability::checker::semantic_history_id(&history).expect("id");
    evidence.report["history_id"] = serde_json::json!(history_id);
    evidence.faults.push(super::super::FaultObservation {
        id: "restart".into(),
        mechanism: "process-restart".into(),
        selected: 0,
        applied: 1,
        observed: 2,
        healed: 3,
        recovered: 4,
        effect_ref: effect.clone(),
        effect_record: None,
    });
    for read in &mut evidence.recovery {
        read.ready_event += 5;
        read.stable_membership_event += 5;
    }
    expected.fault.profile.fault = crate::live_reliability::fault::Mechanism::ProcessRestart {
        endpoint: expected.admitted.profile().endpoints[0].clone(),
        down_ms: 5_000,
        snapshot_catch_up: spec.is_snapshot_catch_up,
    };
    expected.fault.profile.heal_deadline_ms = spec.heal_deadline_ms;
    expected.fault.effect_ref = Some(effect);
    expected.checked = super::support::checked(&evidence);
    debug_assert_eq!(evidence.faults.len(), 1);
    debug_assert_eq!(expected.fault.profile.heal_deadline_ms, spec.heal_deadline_ms);
    (expected, evidence)
}

// r[verify molten.consensus.live_catch_up_heal_deadline]
#[test]
fn catch_up_restart_down_for_the_whole_fault_phase_imports() {
    for disruption_ms in [R5_DISRUPTION_MS, CATCH_UP_HEAL_DEADLINE_MS] {
        let (expected, evidence) = restart_run(RestartSpec {
            is_snapshot_catch_up: true,
            heal_deadline_ms: CATCH_UP_HEAL_DEADLINE_MS,
            disruption_ms,
        });
        let receipt = super::super::import(&expected, &evidence).expect("catch-up restart imports");
        assert_eq!(receipt.status, "bounded-valid", "{disruption_ms}");
    }
}

// r[verify molten.consensus.live_catch_up_heal_deadline]
#[test]
fn catch_up_disruption_beyond_its_declared_deadline_is_denied() {
    let fault = Some(super::super::Issue::Fault);
    let (expected, evidence) = restart_run(RestartSpec {
        is_snapshot_catch_up: true,
        heal_deadline_ms: CATCH_UP_HEAL_DEADLINE_MS,
        disruption_ms: CATCH_UP_HEAL_DEADLINE_MS + 1,
    });
    assert_eq!(issue(&expected, &evidence), fault);
    let (expected, evidence) = restart_run(RestartSpec {
        is_snapshot_catch_up: true,
        heal_deadline_ms: R5_DISRUPTION_MS - 1,
        disruption_ms: R5_DISRUPTION_MS,
    });
    assert_eq!(issue(&expected, &evidence), fault);
    let (expected, evidence) = restart_run(RestartSpec {
        is_snapshot_catch_up: true,
        heal_deadline_ms: CATCH_UP_HEAL_DEADLINE_MS + 1,
        disruption_ms: R5_DISRUPTION_MS,
    });
    assert_eq!(issue(&expected, &evidence), fault);
}

// r[verify molten.consensus.live_catch_up_heal_deadline]
#[test]
fn catch_up_restart_keeps_the_generic_recovery_and_hold_bounds() {
    let fault = Some(super::super::Issue::Fault);
    let spec = RestartSpec {
        is_snapshot_catch_up: true,
        heal_deadline_ms: CATCH_UP_HEAL_DEADLINE_MS,
        disruption_ms: R5_DISRUPTION_MS,
    };
    let (mut expected, evidence) = restart_run(spec);
    expected.fault.profile.recovery_deadline_ms = 120_001;
    assert_eq!(issue(&expected, &evidence), fault);
    let (mut expected, evidence) = restart_run(spec);
    expected.fault.profile.fault = crate::live_reliability::fault::Mechanism::ProcessRestart {
        endpoint: expected.admitted.profile().endpoints[0].clone(),
        down_ms: 120_001,
        snapshot_catch_up: true,
    };
    assert_eq!(issue(&expected, &evidence), fault);
}

// r[verify molten.consensus.live_catch_up_heal_deadline]
#[test]
fn catch_up_restart_over_a_plan_below_the_snapshot_threshold_is_denied() {
    let mut read_heavy = super::support::catch_up_profile();
    read_heavy.write_weight = 1;
    let generic = molten_reliability_model_core::fault::MAX_FAULT_BOUND_MS;
    let (expected, evidence) = restart_run_over(read_heavy.clone(), RestartSpec {
        is_snapshot_catch_up: false,
        heal_deadline_ms: generic,
        disruption_ms: generic,
    });
    assert_eq!(super::super::import(&expected, &evidence).expect("plain restart").status, "bounded-valid");
    let (expected, evidence) = restart_run_over(read_heavy, RestartSpec {
        is_snapshot_catch_up: true,
        heal_deadline_ms: CATCH_UP_HEAL_DEADLINE_MS,
        disruption_ms: R5_DISRUPTION_MS,
    });
    assert_eq!(issue(&expected, &evidence), Some(super::super::Issue::Fault));
}

// r[verify molten.consensus.live_catch_up_heal_deadline]
#[test]
fn plain_restart_keeps_the_generic_heal_deadline() {
    let generic = molten_reliability_model_core::fault::MAX_FAULT_BOUND_MS;
    let (expected, evidence) = restart_run(RestartSpec {
        is_snapshot_catch_up: false,
        heal_deadline_ms: generic,
        disruption_ms: generic,
    });
    assert_eq!(super::super::import(&expected, &evidence).expect("plain restart").status, "bounded-valid");
    let fault = Some(super::super::Issue::Fault);
    let (expected, evidence) = restart_run(RestartSpec {
        is_snapshot_catch_up: false,
        heal_deadline_ms: generic,
        disruption_ms: R5_DISRUPTION_MS,
    });
    assert_eq!(issue(&expected, &evidence), fault);
    let (expected, evidence) = restart_run(RestartSpec {
        is_snapshot_catch_up: false,
        heal_deadline_ms: CATCH_UP_HEAL_DEADLINE_MS,
        disruption_ms: R5_DISRUPTION_MS,
    });
    assert_eq!(issue(&expected, &evidence), fault);
}

// r[verify molten.consensus.live_catch_up_heal_deadline]
#[test]
fn nickel_states_the_catch_up_heal_cap_and_the_cohort_declares_it() {
    let cap = format!("let CatchUpMilliseconds = Bounded {CATCH_UP_HEAL_DEADLINE_MS} in");
    assert_eq!(CONTRACTS.matches(cap.as_str()).count(), 1, "contracts.ncl no longer states {cap}");
    let declared = format!("heal_deadline_ms = {CATCH_UP_HEAL_DEADLINE_MS},");
    assert_eq!(COHORT.matches(declared.as_str()).count(), 1, "cohort-campaign.ncl no longer declares {declared}");
    assert!(COHORT.contains("Faults.snapshot_catch_up endpoints catch_up_bounds"));
}
