use super::*;

/// The harness trace values of runtime events, in order.
pub(super) fn event_values(events: &[crate::engine::RuntimeEvent]) -> Result<Vec<preserves::IOValue>> {
    events.iter().map(super::super::schema::event_value).collect()
}

/// The trace value of a kernel predicate receipt.
pub(super) fn predicate_receipt_value(value: &molten_preserves_core::model::PackedValue) -> Result<preserves::IOValue> {
    crate::codec::iovalue_from_packed(value)
}

pub(super) fn step_predicate_receipts(
    step: &super::super::core::CoreStep,
    before: &crate::engine::RuntimeSnapshot,
    after: &crate::engine::RuntimeSnapshot,
) -> Result<Vec<preserves::IOValue>> {
    match step {
        super::super::core::CoreStep::Observe { actor, pattern } => {
            let observer = RuntimeObserver {
                actor: actor.clone(),
                pattern: pattern.clone(),
                facet: None,
            };
            let receipt = crate::engine::evaluate_observe_initial_delivery(before, &observer)?.receipt;
            Ok(vec![predicate_receipt_value(&receipt.value)?])
        }
        super::super::core::CoreStep::Assert { value, .. } | super::super::core::CoreStep::Retract { value, .. } => {
            let live_owners = after.assertions.iter().map(|assertion| assertion.actor.clone()).collect();
            let receipt = crate::engine::evaluate_assertion_visibility(after, value, &live_owners).receipt;
            Ok(vec![predicate_receipt_value(&receipt.value)?])
        }
        super::super::core::CoreStep::Send { .. }
        | super::super::core::CoreStep::Clock { .. }
        | super::super::core::CoreStep::Random { .. } => Ok(Vec::new()),
    }
}

pub(super) fn replay_effect_events(
    state: &mut super::super::core::RuntimeState,
    step: &super::super::core::CoreStep,
    step_index: u64,
    replay_effect_log: &[super::super::schema::EffectLogEntry],
    replay_effect_index: &mut usize,
) -> Result<Vec<preserves::IOValue>> {
    let Some(request) = state.begin_effect_for_step(step)? else {
        if !is_dataspace_turn(step) {
            return event_values(&state.apply_step(step));
        }
        let before = state.snapshot();
        let turn = state.begin_turn(step);
        let (runtime_events, receipt) = state.commit_turn_with_predicate_receipt(turn)?;
        let after = state.snapshot();
        let mut events = vec![predicate_receipt_value(&receipt.value)?];
        events.extend(event_values(&runtime_events)?);
        events.extend(step_predicate_receipts(step, &before, &after)?);
        return Ok(events);
    };

    let Some(entry) = replay_effect_log.get(*replay_effect_index) else {
        return Err(divergence(
            "effect-log",
            Some(step_index),
            format!("entry {}", *replay_effect_index),
            "missing",
            "recorded effect log ended before effect request",
        ));
    };
    let request_value = super::super::schema::event_value(&request)?;
    let request_hash = crate::codec::canonical_hash(&request_value)?;
    let recorded_request_hash = crate::codec::canonical_hash(&entry.request)?;
    if request_hash != recorded_request_hash {
        return Err(divergence(
            "effect-request",
            Some(step_index),
            recorded_request_hash,
            request_hash,
            "effect request does not match recorded log",
        ));
    }

    let (response_sequence, response_value) =
        super::super::schema::effect_response_sequence_and_value(&entry.response)?;
    let request_sequence = super::super::schema::effect_request_sequence(&entry.request)?;
    if response_sequence != request_sequence {
        return Err(divergence(
            "effect-log",
            Some(step_index),
            request_sequence.to_string(),
            response_sequence.to_string(),
            "recorded effect request/response sequence mismatch",
        ));
    }

    let response = state.apply_recorded_effect_response(&request, response_value)?;
    let response_value = super::super::schema::event_value(&response)?;
    let response_hash = crate::codec::canonical_hash(&response_value)?;
    let recorded_response_hash = crate::codec::canonical_hash(&entry.response)?;
    if response_hash != recorded_response_hash {
        return Err(divergence(
            "effect-response",
            Some(step_index),
            recorded_response_hash,
            response_hash,
            "effect response does not match recorded log",
        ));
    }

    *replay_effect_index = (*replay_effect_index).saturating_add(1);
    debug_assert_eq!(request_hash, recorded_request_hash);
    debug_assert_eq!(response_hash, recorded_response_hash);
    with_time_random_handler_receipt(step, step_index, vec![request_value, response_value])
}

pub(super) fn with_time_random_handler_receipt(
    step: &super::super::core::CoreStep,
    step_index: u64,
    events: Vec<preserves::IOValue>,
) -> Result<Vec<preserves::IOValue>> {
    let (effect, actor) = match step {
        super::super::core::CoreStep::Clock { actor } => ("clock", actor.as_str()),
        super::super::core::CoreStep::Random { actor, .. } => ("random", actor.as_str()),
        super::super::core::CoreStep::Send { .. }
        | super::super::core::CoreStep::Observe { .. }
        | super::super::core::CoreStep::Assert { .. }
        | super::super::core::CoreStep::Retract { .. } => return Ok(events),
    };
    if events.len() != 2 {
        return Err(Failure::invalid_harness(format!(
            "deterministic {effect} handler expected request and response events at step {step_index}"
        )));
    }
    let request_ref = crate::codec::canonical_hash(&events[0])?;
    let response_ref = crate::codec::canonical_hash(&events[1])?;
    let handler_binding = crate::codec::record("time-random-handler-binding-v1", vec![
        crate::codec::string("local-deterministic"),
        crate::codec::string(effect),
        crate::codec::string(actor),
        crate::codec::u64_value(step_index),
    ]);
    let handler_binding_ref = crate::codec::canonical_hash(&handler_binding)?;
    let receipt = crate::codec::record("time-random-handler-receipt-v1", vec![
        crate::codec::string("molten.effects.time-random-handler.v1"),
        crate::codec::record("profile", vec![crate::codec::string("local-deterministic")]),
        crate::codec::record("effect", vec![crate::codec::string(effect)]),
        crate::codec::record("actor", vec![crate::codec::string(actor)]),
        crate::codec::record("request-ref", vec![crate::codec::string(&request_ref)]),
        crate::codec::record("handler-binding-ref", vec![crate::codec::string(&handler_binding_ref)]),
        crate::codec::record("response-ref", vec![crate::codec::string(&response_ref)]),
        crate::codec::record("decision", vec![crate::codec::string("pass")]),
        crate::codec::record("checks", vec![crate::codec::record("check", vec![
            crate::codec::string("deny-by-default-bypassed-only-by-local-test-handler"),
            crate::codec::string("pass"),
        ])]),
    ]);
    debug_assert_eq!(events.len(), 2);
    debug_assert!(!handler_binding_ref.is_empty());
    Ok(vec![events[0].clone(), receipt, events[1].clone()])
}

pub(super) fn divergence(
    kind: impl Into<String>,
    step: Option<u64>,
    expected: impl Into<String>,
    actual: impl Into<String>,
    detail: impl Into<String>,
) -> Failure {
    Failure::harness_divergence(HarnessDivergence::new(kind, step, expected, actual, detail))
}

pub(super) struct ActorExecutionInput<'a> {
    pub(super) suite: &'a super::super::schema::Suite,
    pub(super) step: &'a super::super::core::CoreStep,
    pub(super) step_index: u64,
    pub(super) step_ref: &'a str,
    pub(super) actor_input: &'a preserves::IOValue,
    pub(super) hostcall_request: &'a preserves::IOValue,
    pub(super) hostcall_decision: &'a preserves::IOValue,
    pub(super) admission_decision: &'a crate::engine::GateDecision,
}

pub(super) struct ActorExecutionEvents {
    pub(super) steel: Option<preserves::IOValue>,
    pub(super) wasm: Option<preserves::IOValue>,
}
