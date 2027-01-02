use super::super::*;

fn vat_replay_divergence(
    expected: &types::VatReplayRun,
    actual: &types::VatReplayRun,
) -> types::VatReplayDivergenceKind {
    debug_assert!(!expected.run_ref.is_empty());
    debug_assert!(!actual.run_ref.is_empty());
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

pub(crate) fn vat_replay_receipt_value(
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
    debug_assert!(!diagnostics.is_empty());
    debug_assert_eq!(decision == "pass", divergence == types::VatReplayDivergenceKind::None);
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
    let mut diagnostics = Vec::with_capacity(4);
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
    debug_assert_eq!(diagnostics.len(), 4);
    debug_assert!(diagnostics.iter().all(|item| !item.is_empty()));
    diagnostics
}
