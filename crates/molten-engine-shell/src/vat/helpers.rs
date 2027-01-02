use super::*;

fn effects(run_input: &self::replay::RunInput, input_ref: &str) -> Result<self::timetravel::Effects> {
    let effect_request = types::record("vat-replay-effect-request-v1", vec![
        types::string("clock"),
        types::string("logical-time"),
        types::record("input-ref", vec![types::string(input_ref)]),
        types::record("profile", vec![types::string("replay")]),
    ]);
    let effect_request_ref = types::canonical_hash(&effect_request)?;
    let effect_response = types::record("vat-replay-effect-response-v1", vec![
        types::string(run_input.effect_response),
        types::record("request-ref", vec![types::string(&effect_request_ref)]),
        types::record("source", vec![types::string("recorded-effect-log")]),
    ]);
    let effect_response_ref = types::canonical_hash(&effect_response)?;
    let random_request = types::record("vat-replay-effect-request-v1", vec![
        types::string("random"),
        types::string(run_input.random_sequence),
        types::record("input-ref", vec![types::string(input_ref)]),
        types::record("profile", vec![types::string("replay")]),
    ]);
    let random_request_ref = types::canonical_hash(&random_request)?;
    let random_response = types::record("vat-replay-effect-response-v1", vec![
        types::string(run_input.random_response),
        types::record("request-ref", vec![types::string(&random_request_ref)]),
        types::record("source", vec![types::string("seeded-prng")]),
    ]);
    let random_response_ref = types::canonical_hash(&random_response)?;
    Ok(self::timetravel::Effects {
        effect_request_ref,
        effect_response_ref,
        random_request_ref,
        random_response_ref,
    })
}

fn tail(
    run_input: &self::replay::RunInput,
    objects: &self::timetravel::Objects,
    inputs: &self::timetravel::Inputs,
    effects: &self::timetravel::Effects,
) -> Result<self::timetravel::Tail> {
    let policy_decision = types::record("vat-replay-policy-decision-v1", vec![
        types::string(run_input.policy_decision),
        types::record("input-ref", vec![types::string(&inputs.input_ref)]),
        types::record("effect-response-ref", vec![types::string(&effects.effect_response_ref)]),
        types::record("random-response-ref", vec![types::string(&effects.random_response_ref)]),
    ]);
    let policy_decision_ref = types::canonical_hash(&policy_decision)?;
    let final_state = types::record("vat-replay-final-state-v1", vec![
        types::record("initial-state-ref", vec![types::string(&inputs.initial_state_ref)]),
        types::record("input-ref", vec![types::string(&inputs.input_ref)]),
        types::record("effect-response-ref", vec![types::string(&effects.effect_response_ref)]),
        types::record("random-response-ref", vec![types::string(&effects.random_response_ref)]),
        types::record("policy-decision-ref", vec![types::string(&policy_decision_ref)]),
        types::record("state-marker", vec![types::string(run_input.state_marker)]),
        types::sequence([objects.root_ref.clone(), objects.helper_ref.clone()].iter().map(types::string).collect()),
    ]);
    let final_state_hash = types::canonical_hash(&final_state)?;
    let trace = types::record("vat-replay-turn-trace-v1", vec![
        types::string("turn:replay:0001"),
        types::record("scheduler-key", vec![types::string("logical:0:priority:0:queue:0:vat:fixture:local")]),
        types::record("input-ref", vec![types::string(&inputs.input_ref)]),
        types::record("effect-request-ref", vec![types::string(&effects.effect_request_ref)]),
        types::record("effect-response-ref", vec![types::string(&effects.effect_response_ref)]),
        types::record("random-request-ref", vec![types::string(&effects.random_request_ref)]),
        types::record("random-response-ref", vec![types::string(&effects.random_response_ref)]),
        types::record("policy-decision-ref", vec![types::string(&policy_decision_ref)]),
        types::record("after-state-ref", vec![types::string(&final_state_hash)]),
    ]);
    let trace_ref = types::canonical_hash(&trace)?;
    Ok(self::timetravel::Tail {
        policy_decision_ref,
        final_state_hash,
        trace_ref,
    })
}

fn run_value(
    run_input: &self::replay::RunInput,
    inputs: &self::timetravel::Inputs,
    effects: &self::timetravel::Effects,
    tail: &self::timetravel::Tail,
) -> IoValue {
    let self::timetravel::Effects {
        effect_request_ref,
        effect_response_ref,
        random_request_ref,
        random_response_ref,
    } = effects;
    let self::timetravel::Tail {
        policy_decision_ref,
        final_state_hash,
        trace_ref,
    } = tail;
    types::record("vat-deterministic-replay-run-v1", vec![
        types::string(types::RUNTIME_VAT_REPLAY_FIXTURE_SCHEMA),
        types::record("profile", vec![types::string("replay")]),
        types::record("seed", vec![types::string(run_input.seed)]),
        types::record("initial-state-ref", vec![types::string(&inputs.initial_state_ref)]),
        types::record("input-ref", vec![types::string(&inputs.input_ref)]),
        types::record("effect-request-ref", vec![types::string(effect_request_ref)]),
        types::record("effect-response-ref", vec![types::string(effect_response_ref)]),
        types::record("random-request-ref", vec![types::string(random_request_ref)]),
        types::record("random-response-ref", vec![types::string(random_response_ref)]),
        types::record("policy-decision-ref", vec![types::string(policy_decision_ref)]),
        types::record("trace-ref", vec![types::string(trace_ref)]),
        types::record("final-state-ref", vec![types::string(final_state_hash)]),
        types::record("external-effects", vec![types::string("denied")]),
    ])
}

pub(super) fn vat_replay_run(run_input: self::replay::RunInput) -> Result<types::VatReplayRun> {
    let objects = self::timetravel::objects()?;
    let inputs = self::timetravel::inputs(&run_input, &objects)?;
    let effects = effects(&run_input, &inputs.input_ref)?;
    let tail = tail(&run_input, &objects, &inputs, &effects)?;
    let value = run_value(&run_input, &inputs, &effects, &tail);
    let run_ref = types::canonical_hash(&value)?;
    let self::timetravel::Effects {
        effect_request_ref,
        effect_response_ref,
        random_request_ref,
        random_response_ref,
    } = effects;
    let self::timetravel::Tail {
        policy_decision_ref,
        final_state_hash,
        trace_ref,
    } = tail;
    Ok(types::VatReplayRun {
        value,
        run_ref,
        trace_ref,
        effect_request_ref,
        effect_response_ref,
        random_request_ref,
        random_response_ref,
        policy_decision_ref,
        final_state_hash,
    })
}

fn vat_replay_divergence(
    expected: &types::VatReplayRun,
    actual: &types::VatReplayRun,
) -> types::VatReplayDivergenceKind {
    if expected.run_ref == actual.run_ref {
        return types::VatReplayDivergenceKind::None;
    }
    if expected.effect_request_ref != actual.effect_request_ref {
        return types::VatReplayDivergenceKind::Input;
    }
    if expected.effect_response_ref != actual.effect_response_ref {
        return types::VatReplayDivergenceKind::EffectResponse;
    }
    if expected.random_request_ref != actual.random_request_ref {
        return types::VatReplayDivergenceKind::EffectRequest;
    }
    if expected.random_response_ref != actual.random_response_ref {
        return types::VatReplayDivergenceKind::EffectResponse;
    }
    if expected.policy_decision_ref != actual.policy_decision_ref {
        return types::VatReplayDivergenceKind::PolicyDecision;
    }
    types::VatReplayDivergenceKind::StateHash
}

pub(super) fn vat_replay_receipt_value(
    expected: &types::VatReplayRun,
    actual: &types::VatReplayRun,
) -> Result<IoValue> {
    let divergence = vat_replay_divergence(expected, actual);
    let decision = if divergence == types::VatReplayDivergenceKind::None {
        "pass"
    } else {
        "deny"
    };
    let diagnostics = vat_replay_diagnostics(divergence);
    Ok(types::record("vat-replay-receipt-v1", vec![
        types::string(types::RUNTIME_VAT_REPLAY_FIXTURE_SCHEMA),
        types::string(decision),
        types::record("profile", vec![types::string("replay")]),
        types::record("expected-run-ref", vec![types::string(&expected.run_ref)]),
        types::record("actual-run-ref", vec![types::string(&actual.run_ref)]),
        types::record("divergence", vec![types::string(divergence.as_str())]),
        types::record("expected-trace-ref", vec![types::string(&expected.trace_ref)]),
        types::record("actual-trace-ref", vec![types::string(&actual.trace_ref)]),
        types::record("expected-random-request-ref", vec![types::string(&expected.random_request_ref)]),
        types::record("actual-random-request-ref", vec![types::string(&actual.random_request_ref)]),
        types::record("expected-random-response-ref", vec![types::string(&expected.random_response_ref)]),
        types::record("actual-random-response-ref", vec![types::string(&actual.random_response_ref)]),
        types::record("expected-policy-decision-ref", vec![types::string(&expected.policy_decision_ref)]),
        types::record("actual-policy-decision-ref", vec![types::string(&actual.policy_decision_ref)]),
        types::record("expected-final-state-ref", vec![types::string(&expected.final_state_hash)]),
        types::record("actual-final-state-ref", vec![types::string(&actual.final_state_hash)]),
        types::sequence(diagnostics.iter().map(types::string).collect()),
    ]))
}

fn vat_replay_diagnostics(divergence: types::VatReplayDivergenceKind) -> Vec<String> {
    let mut diagnostics = Vec::with_capacity(3);
    diagnostics.push("replay-profile-denies-real-external-effects".to_string());
    diagnostics.push("logical-clock-response-stable".to_string());
    diagnostics.push("seeded-random-response-stable".to_string());
    match divergence {
        types::VatReplayDivergenceKind::None => {
            diagnostics.push("deterministic-replay-identical-trace-and-state".to_string())
        }
        types::VatReplayDivergenceKind::Input => diagnostics.push("first-divergence-input".to_string()),
        types::VatReplayDivergenceKind::EffectRequest => {
            diagnostics.push("first-divergence-effect-request".to_string())
        }
        types::VatReplayDivergenceKind::EffectResponse => {
            diagnostics.push("first-divergence-effect-response".to_string())
        }
        types::VatReplayDivergenceKind::PolicyDecision => {
            diagnostics.push("first-divergence-policy-decision".to_string())
        }
        types::VatReplayDivergenceKind::StateHash => diagnostics.push("first-divergence-state-hash".to_string()),
    }
    diagnostics
}

pub(super) struct AuthorityEdge<'a> {
    pub(super) from_ref: &'a str,
    pub(super) to_ref: &'a str,
    pub(super) edge_kind: &'a str,
}

pub(super) fn authority_edge_value(edge: AuthorityEdge<'_>) -> IoValue {
    types::record("authority-edge-v1", vec![
        types::string(edge.from_ref),
        types::string(edge.to_ref),
        types::string(edge.edge_kind),
    ])
}

pub(super) fn authority_descriptor_ref(authority_kind: crate::RuntimeObjectAuthorityKind) -> Result<String> {
    types::canonical_hash(&types::record("vat-authority-descriptor-v1", vec![types::string(authority_kind.as_str())]))
}

pub(super) struct VersionedObject<'a> {
    pub(super) object_id: &'a str,
    pub(super) schema_version: &'a str,
    pub(super) state: &'a str,
}

pub(super) fn versioned_object_value(object: VersionedObject<'_>) -> IoValue {
    types::record("vat-versioned-object-v1", vec![
        types::string(object.object_id),
        types::string(object.schema_version),
        types::string(object.state),
    ])
}

pub(super) fn debug_diagnostics(receipts: &[IoValue]) -> Result<Vec<String>> {
    let mut diagnostics = Vec::with_capacity(receipts.len().saturating_add(1));
    for receipt in receipts {
        let receipt_ref = types::canonical_hash(receipt)?;
        diagnostics.push(format!("debug-receipt:{receipt_ref}"));
    }
    diagnostics.push("evidence-only-debugging-surface".to_string());
    Ok(diagnostics)
}

pub(super) fn sorted_refs(mut refs: Vec<String>) -> Vec<String> {
    refs.sort();
    refs.dedup();
    refs
}

pub(super) fn fixture_diagnostics(receipts: &[crate::RuntimePredicateReceipt]) -> Vec<String> {
    let mut diagnostics = Vec::new();
    if receipts.iter().any(|receipt| receipt.decision == crate::PredicateDecision::Deny) {
        diagnostics.push("expected-denials-present".to_string());
    }
    if receipts.iter().all(|receipt| receipt.decision == crate::PredicateDecision::Pass) {
        diagnostics.push("missing-negative-coverage".to_string());
    }
    diagnostics
}

/// The receipt values of kernel predicate receipts, in the shell's `IOValue` form.
pub(super) fn receipt_values(receipts: &[crate::RuntimePredicateReceipt]) -> Result<Vec<IoValue>> {
    receipts.iter().map(|receipt| molten_preserves_shell::iovalue_from_packed(&receipt.value)).collect()
}
