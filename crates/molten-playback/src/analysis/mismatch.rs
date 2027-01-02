use super::*;

pub(super) fn first_divergence(
    expected: &ReplayRunParts,
    actual: &ReplayRunParts,
    variant: ReplayFixtureVariant,
) -> ReplayDivergenceKind {
    if variant == ReplayFixtureVariant::MissingRecordedEffect {
        return ReplayDivergenceKind::LiveEffect;
    }
    first_divergence_between_parts(expected, actual)
}

pub(super) fn first_divergence_between_parts(
    expected: &ReplayRunParts,
    actual: &ReplayRunParts,
) -> ReplayDivergenceKind {
    if expected.identity_ref != actual.identity_ref {
        return ReplayDivergenceKind::Identity;
    }
    if expected.scheduler_ref != actual.scheduler_ref {
        return ReplayDivergenceKind::Scheduler;
    }
    if expected.input_ref != actual.input_ref {
        return ReplayDivergenceKind::Input;
    }
    if expected.effect_request_ref != actual.effect_request_ref {
        return ReplayDivergenceKind::EffectRequest;
    }
    if expected.effect_response_ref != actual.effect_response_ref {
        return ReplayDivergenceKind::EffectResponse;
    }
    if expected.policy_decision_ref != actual.policy_decision_ref {
        return ReplayDivergenceKind::PolicyDecision;
    }
    if expected.action_ref != actual.action_ref {
        return ReplayDivergenceKind::Action;
    }
    if expected.receipt_ref != actual.receipt_ref {
        return ReplayDivergenceKind::Receipt;
    }
    if expected.output_ref != actual.output_ref {
        return ReplayDivergenceKind::Output;
    }
    if expected.after_state_ref != actual.after_state_ref {
        return ReplayDivergenceKind::StateHash;
    }
    debug_assert_eq!(expected.identity_ref, actual.identity_ref);
    debug_assert_eq!(expected.after_state_ref, actual.after_state_ref);
    ReplayDivergenceKind::None
}

#[derive(Clone, Copy)]
#[octet::sealed_enum]
enum ReplayRefVectorKind {
    Turn,
    EffectLog,
    Output,
}

struct ReplayRefPair<'a> {
    expected_ref: &'a str,
    actual_ref: &'a str,
}

struct DivergenceTarget<'a> {
    kind: &'a str,
    field_path: &'a str,
}

pub(super) fn first_multiturn_divergence(
    expected: ReplayTraceSummary,
    actual: ReplayTraceSummary,
) -> Option<ReplayDivergencePath> {
    if expected.run_identity_ref != actual.run_identity_ref {
        return Some(summary_divergence(
            DivergenceTarget {
                kind: "run-identity",
                field_path: "identity.ref",
            },
            &expected,
            &actual,
            ReplayRefPair {
                expected_ref: &expected.run_identity_ref,
                actual_ref: &actual.run_identity_ref,
            },
        ));
    }
    if let Some(divergence) = first_boundary_divergence(&expected, &actual) {
        return Some(divergence);
    }
    if let Some(divergence) = first_ref_vector_divergence(ReplayRefVectorKind::EffectLog, &expected, &actual) {
        return Some(divergence);
    }
    if let Some(divergence) = first_ref_vector_divergence(ReplayRefVectorKind::Output, &expected, &actual) {
        return Some(divergence);
    }
    if expected.final_state_ref != actual.final_state_ref {
        return Some(summary_divergence(
            DivergenceTarget {
                kind: "final-state",
                field_path: "final-state-ref",
            },
            &expected,
            &actual,
            ReplayRefPair {
                expected_ref: &expected.final_state_ref,
                actual_ref: &actual.final_state_ref,
            },
        ));
    }
    debug_assert_eq!(expected.run_identity_ref, actual.run_identity_ref);
    debug_assert_eq!(expected.final_state_ref, actual.final_state_ref);
    first_ref_vector_divergence(ReplayRefVectorKind::Turn, &expected, &actual)
}

fn first_boundary_divergence(
    expected: &ReplayTraceSummary,
    actual: &ReplayTraceSummary,
) -> Option<ReplayDivergencePath> {
    let max_items = expected.boundary_refs.len().max(actual.boundary_refs.len());
    for index in 0..max_items {
        let expected_boundary = expected.boundary_refs.get(index);
        let actual_boundary = actual.boundary_refs.get(index);
        match (expected_boundary, actual_boundary) {
            (Some(expected_boundary), Some(actual_boundary)) if expected_boundary == actual_boundary => {}
            (Some(expected_boundary), Some(actual_boundary)) => {
                return Some(boundary_divergence(expected_boundary, actual_boundary, expected, actual));
            }
            (Some(expected_boundary), None) => {
                return Some(missing_boundary_divergence(expected_boundary, expected, actual, "missing-actual"));
            }
            (None, Some(actual_boundary)) => {
                return Some(missing_boundary_divergence(actual_boundary, expected, actual, "missing-expected"));
            }
            (None, None) => {}
        }
    }
    debug_assert_eq!(expected.boundary_refs.len(), actual.boundary_refs.len());
    debug_assert_eq!(expected.boundary_refs, actual.boundary_refs);
    None
}

fn first_ref_vector_divergence(
    kind: ReplayRefVectorKind,
    expected: &ReplayTraceSummary,
    actual: &ReplayTraceSummary,
) -> Option<ReplayDivergencePath> {
    let (kind_label, path_prefix, expected_refs, actual_refs) = replay_ref_vector(kind, expected, actual);
    let max_items = expected_refs.len().max(actual_refs.len());
    for index in 0..max_items {
        let expected_ref = expected_refs.get(index).map(String::as_str).unwrap_or("none");
        let actual_ref = actual_refs.get(index).map(String::as_str).unwrap_or("none");
        if expected_ref != actual_ref {
            let field_path = format!("{path_prefix}[{index}]");
            return Some(summary_divergence(
                DivergenceTarget {
                    kind: kind_label,
                    field_path: &field_path,
                },
                expected,
                actual,
                ReplayRefPair {
                    expected_ref,
                    actual_ref,
                },
            ));
        }
    }
    debug_assert_eq!(expected_refs.len(), actual_refs.len());
    debug_assert_eq!(expected_refs, actual_refs);
    None
}

fn replay_ref_vector<'a>(
    kind: ReplayRefVectorKind,
    expected: &'a ReplayTraceSummary,
    actual: &'a ReplayTraceSummary,
) -> (&'static str, &'static str, &'a [String], &'a [String]) {
    match kind {
        ReplayRefVectorKind::Turn => ("turn", "turn-refs", &expected.turn_refs, &actual.turn_refs),
        ReplayRefVectorKind::EffectLog => {
            ("effect-log", "effect-log-refs", &expected.effect_log_refs, &actual.effect_log_refs)
        }
        ReplayRefVectorKind::Output => ("output", "output-refs", &expected.output_refs, &actual.output_refs),
    }
}

fn boundary_divergence(
    expected_boundary: &ReplayBoundaryRef,
    actual_boundary: &ReplayBoundaryRef,
    expected: &ReplayTraceSummary,
    actual: &ReplayTraceSummary,
) -> ReplayDivergencePath {
    ReplayDivergencePath {
        turn_index: expected_boundary.turn_index,
        event_index: expected_boundary.event_index,
        boundary_kind: expected_boundary.boundary_kind.clone(),
        actor_id: expected_boundary.actor_id.clone(),
        session_id: expected_boundary.session_id.clone(),
        vat_id: expected_boundary.vat_id.clone(),
        field_path: expected_boundary.field_path.clone(),
        expected_ref: expected_boundary.boundary_ref.clone(),
        actual_ref: actual_boundary.boundary_ref.clone(),
        handler_profile_ref: expected.handler_profile_ref.clone().min(actual.handler_profile_ref.clone()),
        redaction_status: "refs-only".to_string(),
    }
}

fn missing_boundary_divergence(
    boundary: &ReplayBoundaryRef,
    expected: &ReplayTraceSummary,
    actual: &ReplayTraceSummary,
    missing_side: &str,
) -> ReplayDivergencePath {
    let (expected_ref, actual_ref) = match missing_side {
        "missing-expected" => ("none", boundary.boundary_ref.as_str()),
        "missing-actual" => (boundary.boundary_ref.as_str(), "none"),
        _ => (boundary.boundary_ref.as_str(), boundary.boundary_ref.as_str()),
    };
    summary_divergence(
        DivergenceTarget {
            kind: &boundary.boundary_kind,
            field_path: &boundary.field_path,
        },
        expected,
        actual,
        ReplayRefPair {
            expected_ref,
            actual_ref,
        },
    )
}

fn summary_divergence(
    target: DivergenceTarget<'_>,
    expected: &ReplayTraceSummary,
    actual: &ReplayTraceSummary,
    refs: ReplayRefPair<'_>,
) -> ReplayDivergencePath {
    ReplayDivergencePath {
        turn_index: FIRST_REPLAY_TURN_INDEX,
        event_index: FIRST_REPLAY_TURN_INDEX,
        boundary_kind: target.kind.to_string(),
        actor_id: None,
        session_id: None,
        vat_id: None,
        field_path: target.field_path.to_string(),
        expected_ref: refs.expected_ref.to_string(),
        actual_ref: refs.actual_ref.to_string(),
        handler_profile_ref: expected.handler_profile_ref.clone().min(actual.handler_profile_ref.clone()),
        redaction_status: "refs-only".to_string(),
    }
}
