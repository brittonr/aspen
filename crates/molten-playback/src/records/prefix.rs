use super::*;

pub(super) fn first_divergence_path_value(divergence: ReplayDivergencePath) -> Result<IoValue> {
    validate_divergence_ref(&divergence.expected_ref)?;
    validate_divergence_ref(&divergence.actual_ref)?;
    validate_content_ref(&divergence.handler_profile_ref)?;
    debug_assert!(!divergence.boundary_kind.is_empty());
    debug_assert!(!divergence.field_path.is_empty());
    Ok(record("deterministic-first-divergence-path-v1", vec![
        string(MULTITURN_REPLAY_DIVERGENCE_SCHEMA),
        record("turn-index", vec![u64_value(divergence.turn_index)]),
        record("event-index", vec![u64_value(divergence.event_index)]),
        record("boundary-kind", vec![string(divergence.boundary_kind)]),
        record("actor-id", vec![optional_text(divergence.actor_id)]),
        record("session-id", vec![optional_text(divergence.session_id)]),
        record("vat-id", vec![optional_text(divergence.vat_id)]),
        record("field-path", vec![string(divergence.field_path)]),
        record("expected-ref", vec![string(divergence.expected_ref)]),
        record("actual-ref", vec![string(divergence.actual_ref)]),
        record("handler-profile-ref", vec![string(divergence.handler_profile_ref)]),
        record("redaction-status", vec![string(divergence.redaction_status)]),
        sequence(vec![string("refs-only-no-payloads"), string("evidence-only-no-authority")]),
    ]))
}

pub(super) fn compare_checks(decision: &str) -> Vec<IoValue> {
    vec![
        record("check", vec![string("ordered-turns-compared"), string(decision)]),
        record("check", vec![string("first-semantic-divergence"), string(decision)]),
        record("check", vec![string("refs-only-redaction"), string("pass")]),
        record("check", vec![string("evidence-only-no-authority"), string("pass")]),
    ]
}

pub(super) fn optional_text(value: Option<String>) -> IoValue {
    match value {
        Some(value) => record("some", vec![string(value)]),
        None => record("none", Vec::new()),
    }
}

pub(super) fn validate_prefix_manifest(manifest: &ReplayPrefixManifest) -> Result<()> {
    validate_content_ref(&manifest.manifest_ref)?;
    validate_content_ref(&manifest.run_identity_ref)?;
    validate_content_ref(&manifest.summary_root_ref)?;
    validate_ref_list_bound(&manifest.turn_chunk_refs, "turn chunk refs")?;
    validate_ref_list_bound(&manifest.effect_log_chunk_refs, "effect log chunk refs")
}

pub(super) fn first_prefix_mismatch(expected: &ReplayPrefixManifest, actual: &ReplayPrefixManifest) -> Option<IoValue> {
    if expected.run_identity_ref != actual.run_identity_ref {
        return Some(prefix_mismatch_value(PrefixMismatch {
            kind: "run-identity",
            expected_ref: &expected.run_identity_ref,
            actual_ref: &actual.run_identity_ref,
        }));
    }
    if expected.summary_root_ref != actual.summary_root_ref {
        return Some(prefix_mismatch_value(PrefixMismatch {
            kind: "summary-root",
            expected_ref: &expected.summary_root_ref,
            actual_ref: &actual.summary_root_ref,
        }));
    }
    if let Some(value) = first_prefix_vector_mismatch("turn-chunk", &expected.turn_chunk_refs, &actual.turn_chunk_refs)
    {
        return Some(value);
    }
    debug_assert_eq!(expected.run_identity_ref, actual.run_identity_ref);
    debug_assert_eq!(expected.summary_root_ref, actual.summary_root_ref);
    first_prefix_vector_mismatch("effect-log-chunk", &expected.effect_log_chunk_refs, &actual.effect_log_chunk_refs)
}

fn first_prefix_vector_mismatch(kind: &str, expected_refs: &[String], actual_refs: &[String]) -> Option<IoValue> {
    let max_items = expected_refs.len().max(actual_refs.len());
    for index in 0..max_items {
        let expected_ref = expected_refs.get(index).map(String::as_str).unwrap_or("none");
        let actual_ref = actual_refs.get(index).map(String::as_str).unwrap_or("none");
        if expected_ref != actual_ref {
            let label = format!("{kind}[{index}]");
            return Some(prefix_mismatch_value(PrefixMismatch {
                kind: &label,
                expected_ref,
                actual_ref,
            }));
        }
    }
    None
}

struct PrefixMismatch<'a> {
    kind: &'a str,
    expected_ref: &'a str,
    actual_ref: &'a str,
}

fn prefix_mismatch_value(mismatch: PrefixMismatch<'_>) -> IoValue {
    record("deterministic-replay-prefix-mismatch-v1", vec![
        record("kind", vec![string(mismatch.kind)]),
        record("expected-ref", vec![string(mismatch.expected_ref)]),
        record("actual-ref", vec![string(mismatch.actual_ref)]),
        record("partial-fetch", vec![string("range-receipt-required")]),
    ])
}
