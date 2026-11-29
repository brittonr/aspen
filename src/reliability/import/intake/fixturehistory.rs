//! The synthetic campaign's semantic history, in the order and shape the OnixOS rail records it.

const MS: u64 = 1_000_000;

/// Rail lifecycle order: setup, control waves, fault stages and fault waves, heal, recovery
/// samples, final reads, teardown. Times are controller nanoseconds.
pub(super) fn events(register: &crate::live_reliability::profile::Register, fault_id: &str) -> Vec<serde_json::Value> {
    let admitted = crate::live_reliability::profile::admit(register).expect("admitted register");
    let plan = crate::live_reliability::generator::generate(&admitted).expect("plan");
    let is_restart = fault_id == "restart-leader";
    let lifecycle =
        |phase: &str, ms: u64| serde_json::json!({"kind":"lifecycle","phase":phase,"controller_time_ns":ms * MS});
    let fault = |phase: &str, ms: u64| {
        serde_json::json!({"kind":"fault","fault_attempt_id":fault_id,"phase":phase,
        "effect_record_ref":null,"controller_time_ns":ms * MS})
    };
    let (control, rest) = plan.operations.split_at(3);
    let (fault_wave, finals) = rest.split_at(3);
    let mut events = vec![lifecycle("setup", 1), lifecycle("control", 2)];
    let mut value = crate::live_reliability::generator::Value::Null;
    attempts(&admitted, control, 10, &mut value, &mut events);
    events.extend([lifecycle("fault", 100), fault("selected", 101), fault("applied", 102)]);
    if is_restart {
        events.push(fault("observed", 103));
    }
    attempts(&admitted, fault_wave, 110, &mut value, &mut events);
    if !is_restart {
        events.push(fault("observed", 700));
    }
    events.extend([
        lifecycle("heal", 802),
        lifecycle("recovery", 803),
        lifecycle("stable-membership", 804),
    ]);
    events.extend([lifecycle("stable-membership", 1_004), lifecycle("ready", 1_005)]);
    events.push(lifecycle("final-observation", 1_006));
    attempts(&admitted, finals, 1_010, &mut value, &mut events);
    events.push(lifecycle("teardown", 1_100));
    events
}

/// One acknowledged attempt per operation, one at a time; reads return the last write.
fn attempts(
    admitted: &crate::live_reliability::profile::Admitted,
    operations: &[crate::live_reliability::generator::PlannedOperation],
    start_ms: u64,
    value: &mut crate::live_reliability::generator::Value,
    events: &mut Vec<serde_json::Value>,
) {
    for (operation, offset) in operations.iter().zip(0_u64..) {
        let is_write = operation.function == crate::live_reliability::generator::Function::Write;
        let output = if is_write { None } else { Some(*value) };
        let observation = crate::live_reliability::history::AttemptObservation {
            ordinal: 0,
            event_index: 0,
            started_ns: (start_ms + offset * 2) * MS,
            completed_ns: (start_ms + offset * 2 + 1) * MS,
            source_artifact: super::fixture::reference("placeholder until rendered"),
            outcome: crate::live_reliability::history::PublicOutcome::Acknowledged(output),
        };
        let projected = crate::live_reliability::history::project_attempt(admitted, operation, &observation);
        events.extend(
            projected
                .expect("projected attempt")
                .iter()
                .map(|event| serde_json::to_value(event).expect("event")),
        );
        if is_write {
            *value = operation.value;
        }
    }
}

/// Semantic-history v2 as `build_semantic_history` writes it, indexed by position.
pub(super) fn history(
    admitted: &crate::live_reliability::profile::Admitted,
    events: &[serde_json::Value],
    source: &str,
    effect_ref: &str,
) -> serde_json::Value {
    let mut events = events.to_vec();
    for (event, index) in events.iter_mut().zip(0_u64..) {
        event["event_index"] = serde_json::json!(index);
        match event["kind"].as_str() {
            Some("invoke") => event["source_artifact"] = serde_json::json!(source),
            Some("fault") if event["phase"] != "selected" => event["effect_record_ref"] = serde_json::json!(effect_ref),
            _ => {}
        }
    }
    let count = |kind: &str, phase: Option<&str>| {
        events.iter().filter(|e| e["kind"] == kind && phase.is_none_or(|p| e["phase"] == p)).count()
    };
    let p = admitted.profile();
    serde_json::json!({"schema_version":2,"workload_profile":admitted.profile_ref(),"source_artifact":source,
        "profile":{"profile_id":admitted.profile_ref(),"model":"register","independent_key_decomposition":false,
        "bounds":{"max_operations":p.operations,"max_states":p.evidence.checker_states,
        "max_branches":p.evidence.checker_branches,"max_depth":p.operations,
        "max_memo_bytes":p.evidence.checker_memo_bytes,"max_reductions":p.evidence.checker_reductions}},
        "completeness":{"invocations":count("invoke", None),"completions":count("complete", None),
        "pending":count("invoke", None) - count("complete", None),"applied_faults":count("fault", Some("applied")),
        "observed_faults":count("fault", Some("observed"))},"events":events})
}
