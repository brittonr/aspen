//! The synthetic campaign's semantic history, in the order and shape the OnixOS rail records it.

#![cfg(test)]

const MS: u64 = 1_000_000;

/// How the fault stage looks in the rail history.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Wave {
    /// No fault stages, heal or recovery at all.
    NoFault,
    /// Observed after the fault wave, once the partition's packet counters moved.
    Partition,
    /// Observed right after `applied`: the stopped process or guest VM vanished.
    ProcessLoss,
    /// Observed right after `applied`; fault-wave writes cannot commit without a quorum.
    QuorumLoss,
}

/// Rail lifecycle order: setup, control waves, fault stages and fault waves, heal, recovery
/// samples, final reads, teardown. Times are controller nanoseconds.
pub(super) fn events(
    register: &crate::live_reliability::profile::Register,
    fault_id: &str,
    wave: Wave,
) -> Vec<serde_json::Value> {
    let admitted = crate::live_reliability::profile::admit(register).expect("admitted register");
    let plan = crate::live_reliability::generator::generate(&admitted).expect("plan");
    let (control, rest) = plan.operations.split_at(3);
    let (fault_wave, finals) = rest.split_at(3);
    let mut events = vec![lifecycle("setup", 1), lifecycle("control", 2)];
    let mut value = crate::live_reliability::generator::Value::Null;
    attempts(&admitted, (control, Wave::NoFault), 10, &mut value, &mut events);
    if wave == Wave::NoFault {
        attempts(&admitted, (fault_wave, wave), 110, &mut value, &mut events);
        events.push(lifecycle("stable-membership", 804));
    } else {
        fault_stage(&admitted, (fault_wave, wave), fault_id, &mut value, &mut events);
    }
    events.extend([lifecycle("stable-membership", 1_004), lifecycle("ready", 1_005)]);
    events.push(lifecycle("final-observation", 1_006));
    attempts(&admitted, (finals, Wave::NoFault), 1_010, &mut value, &mut events);
    events.push(lifecycle("teardown", 1_100));
    debug_assert!(!events.is_empty());
    debug_assert_eq!(events.last().and_then(|e| e["phase"].as_str()), Some("teardown"));
    events
}

fn lifecycle(phase: &str, ms: u64) -> serde_json::Value {
    serde_json::json!({"kind":"lifecycle","phase":phase,"controller_time_ns":ms * MS})
}

/// Selected, applied and observed fault stages around the fault wave, then heal and recovery.
fn fault_stage(
    admitted: &crate::live_reliability::profile::Admitted,
    (operations, wave): (&[crate::live_reliability::generator::PlannedOperation], Wave),
    fault_id: &str,
    value: &mut crate::live_reliability::generator::Value,
    events: &mut Vec<serde_json::Value>,
) {
    let fault = |phase: &str, ms: u64| {
        serde_json::json!({"kind":"fault","fault_attempt_id":fault_id,"phase":phase,
        "effect_record_ref":null,"controller_time_ns":ms * MS})
    };
    events.extend([lifecycle("fault", 100), fault("selected", 101), fault("applied", 102)]);
    if wave != Wave::Partition {
        events.push(fault("observed", 103));
    }
    attempts(admitted, (operations, wave), 110, value, events);
    if wave == Wave::Partition {
        events.push(fault("observed", 700));
    }
    events.extend([
        lifecycle("heal", 802),
        lifecycle("recovery", 803),
        lifecycle("stable-membership", 804),
    ]);
}

/// One attempt per operation, one at a time; reads return the last acknowledged write. Under
/// quorum loss the first write times out (`info`) and later writes are denied (`fail`).
fn attempts(
    admitted: &crate::live_reliability::profile::Admitted,
    (operations, wave): (&[crate::live_reliability::generator::PlannedOperation], Wave),
    start_ms: u64,
    value: &mut crate::live_reliability::generator::Value,
    events: &mut Vec<serde_json::Value>,
) {
    let mut has_timed_out = false;
    let initial_len = events.len();
    for (operation, offset) in operations.iter().zip(0_u64..) {
        let is_write = operation.function == crate::live_reliability::generator::Function::Write;
        let outcome = match (is_write, wave == Wave::QuorumLoss) {
            (false, _) => crate::live_reliability::history::PublicOutcome::Acknowledged(Some(*value)),
            (true, false) => crate::live_reliability::history::PublicOutcome::Acknowledged(None),
            (true, true) if has_timed_out => crate::live_reliability::history::PublicOutcome::PreEffectDenied,
            (true, true) => crate::live_reliability::history::PublicOutcome::Timeout,
        };
        has_timed_out |= outcome == crate::live_reliability::history::PublicOutcome::Timeout;
        let is_acknowledged_write = outcome == crate::live_reliability::history::PublicOutcome::Acknowledged(None);
        let observation = crate::live_reliability::history::AttemptObservation {
            ordinal: 0,
            event_index: 0,
            started_ns: (start_ms + offset * 2) * MS,
            completed_ns: (start_ms + offset * 2 + 1) * MS,
            source_artifact: super::fixture::reference("placeholder until rendered"),
            outcome,
        };
        let projected = crate::live_reliability::history::project_attempt(admitted, operation, &observation);
        events.extend(
            projected
                .expect("projected attempt")
                .iter()
                .map(|event| serde_json::to_value(event).expect("event")),
        );
        if is_acknowledged_write {
            *value = operation.value;
        }
    }
    debug_assert!(events.len() >= initial_len);
    debug_assert!(operations.is_empty() || events.len() > initial_len);
}

#[derive(Clone, Copy)]
pub(super) struct RunDigests<'a> {
    pub(super) source: &'a str,
    pub(super) effect_ref: &'a str,
}

/// Semantic-history v2 as `build_semantic_history` writes it, indexed by position.
pub(super) fn history(
    admitted: &crate::live_reliability::profile::Admitted,
    events: &[serde_json::Value],
    digests: RunDigests<'_>,
) -> serde_json::Value {
    let mut events = events.to_vec();
    for (event, index) in events.iter_mut().zip(0_u64..) {
        event["event_index"] = serde_json::json!(index);
        match event["kind"].as_str() {
            Some("invoke") => event["source_artifact"] = serde_json::json!(digests.source),
            Some("fault") if event["phase"] != "selected" => {
                event["effect_record_ref"] = serde_json::json!(digests.effect_ref);
            }
            Some(_) | None => {}
        }
    }
    let count = |kind: &str, phase: Option<&str>| {
        events.iter().filter(|e| e["kind"] == kind && phase.is_none_or(|p| e["phase"] == p)).count()
    };
    let p = admitted.profile();
    let invocations = count("invoke", None);
    let completions = count("complete", None);
    debug_assert!(invocations >= completions);
    debug_assert!(!digests.source.is_empty());
    serde_json::json!({"schema_version":2,"workload_profile":admitted.profile_ref(),"source_artifact":digests.source,
        "profile":{"profile_id":admitted.profile_ref(),"model":"register","independent_key_decomposition":false,
        "bounds":{"max_operations":p.operations,"max_states":p.evidence.checker_states,
        "max_branches":p.evidence.checker_branches,"max_depth":p.operations,
        "max_memo_bytes":p.evidence.checker_memo_bytes,"max_reductions":p.evidence.checker_reductions}},
        "completeness":{"invocations":invocations,"completions":completions,
        "pending":invocations.saturating_sub(completions),"applied_faults":count("fault", Some("applied")),
        "observed_faults":count("fault", Some("observed"))},"events":events})
}
