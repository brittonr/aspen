use super::*;

const MULTITURN_EXPLAIN_SCHEMA: &str = "molten.determinism.multiturn-replay.explain.v1";
const MULTITURN_PREFIX_SCHEMA: &str = "molten.determinism.multiturn-replay.prefix.v1";
const MULTITURN_COMPARISON_FIELD_COUNT: usize = 7;
const MULTITURN_COMPARISON_DECISION_INDEX: usize = 1;
const MULTITURN_COMPARISON_DIVERGENCE_INDEX: usize = 4;
const MULTITURN_COMPARISON_REDACTION_INDEX: usize = 5;

#[derive(Clone, Debug)]
pub struct ReplayExplainReceipt {
    pub value: IoValue,
    pub receipt_ref: String,
    pub decision: String,
    pub first_divergence_ref: Option<String>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ReplayPrefixManifest {
    pub manifest_ref: String,
    pub run_identity_ref: String,
    pub summary_root_ref: String,
    pub turn_chunk_refs: Vec<String>,
    pub effect_log_chunk_refs: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct ReplayPrefixReceipt {
    pub value: IoValue,
    pub receipt_ref: String,
    pub decision: String,
    pub first_mismatch_ref: Option<String>,
}

pub fn explain_replay_comparison_value(value: IoValue) -> Result<ReplayExplainReceipt> {
    let comparison_ref = canonical_hash(&value)?;
    let fields = value
        .collect_simple_record("deterministic-replay-comparison-v1", Some(MULTITURN_COMPARISON_FIELD_COUNT))
        .ok_or_else(|| {
            molten_node_host::error::Failure::invalid_harness("expected <deterministic-replay-comparison-v1 ...>")
        })?;
    require_schema_value(
        &fields[0],
        MULTITURN_REPLAY_COMPARISON_SCHEMA,
        molten_preserves_shell::FieldLabel("multiturn replay comparison"),
    )?;
    let decision = record_string_value(&fields[MULTITURN_COMPARISON_DECISION_INDEX], "decision")?;
    validate_replay_decision(&decision)?;
    let first_divergence_ref =
        record_string_value(&fields[MULTITURN_COMPARISON_DIVERGENCE_INDEX], "first-divergence-ref")?;
    validate_divergence_ref(&first_divergence_ref)?;
    let redaction_status = record_string_value(&fields[MULTITURN_COMPARISON_REDACTION_INDEX], "redaction-status")?;
    let first_divergence = (first_divergence_ref != "none").then_some(first_divergence_ref);
    let value = record("deterministic-replay-explain-v1", vec![
        string(MULTITURN_EXPLAIN_SCHEMA),
        record("decision", vec![string(&decision)]),
        record("comparison-ref", vec![string(&comparison_ref)]),
        record("first-divergence-ref", vec![string(first_divergence.as_deref().unwrap_or("none"))]),
        record("redaction-status", vec![string(redaction_status)]),
        sequence(vec![
            string("canonical-receipt-before-render"),
            string("refs-only-no-payloads"),
            string("evidence-only-no-authority"),
        ]),
    ]);
    let receipt_ref = canonical_hash(&value)?;
    debug_assert!(!receipt_ref.is_empty());
    debug_assert_eq!(first_divergence.is_some(), first_divergence.as_deref() != Some("none"));
    Ok(ReplayExplainReceipt {
        value,
        receipt_ref,
        decision,
        first_divergence_ref: first_divergence,
    })
}

pub fn compare_replay_prefix_manifests(
    expected: ReplayPrefixManifest,
    actual: ReplayPrefixManifest,
) -> Result<ReplayPrefixReceipt> {
    validate_prefix_manifest(&expected)?;
    validate_prefix_manifest(&actual)?;
    let first_mismatch = first_prefix_mismatch(&expected, &actual);
    let first_mismatch_ref = first_mismatch.as_ref().map(canonical_hash).transpose()?;
    let decision = if first_mismatch_ref.is_some() { "deny" } else { "pass" };
    let value = record("deterministic-replay-prefix-comparison-v1", vec![
        string(MULTITURN_PREFIX_SCHEMA),
        record("decision", vec![string(decision)]),
        record("expected-manifest-ref", vec![string(expected.manifest_ref)]),
        record("actual-manifest-ref", vec![string(actual.manifest_ref)]),
        record("first-mismatch-ref", vec![string(first_mismatch_ref.as_deref().unwrap_or("none"))]),
        record("partial-fetch", vec![string("range-receipt-required")]),
        sequence(vec![string("manifest-backed-prefix"), string("evidence-only-no-authority")]),
    ]);
    let receipt_ref = canonical_hash(&value)?;
    debug_assert_eq!(decision == "pass", first_mismatch_ref.is_none());
    debug_assert!(!receipt_ref.is_empty());
    Ok(ReplayPrefixReceipt {
        value,
        receipt_ref,
        decision: decision.to_string(),
        first_mismatch_ref,
    })
}
