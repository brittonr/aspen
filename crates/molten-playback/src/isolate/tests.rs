use super::*;

fn sample_baseline() -> QuarantineBaselineRefs {
    QuarantineBaselineRefs {
        identity_ref: DEFAULT_ARTIFACT_REF.to_string(),
        scheduler_ref: DEFAULT_CLOSURE_REF.to_string(),
        input_ref: DEFAULT_INITIAL_STATE_REF.to_string(),
        effect_request_ref: DEFAULT_SCHEMA_REF.to_string(),
        effect_response_ref: DEFAULT_POLICY_REF.to_string(),
        policy_decision_ref: DEFAULT_CAPABILITY_REF.to_string(),
        action_ref: DEFAULT_REVOCATION_REF.to_string(),
        receipt_ref: DEFAULT_HANDLER_PROFILE_REF.to_string(),
        output_ref: DEFAULT_SEED_REF.to_string(),
        after_state_ref: DEFAULT_RUNTIME_REF.to_string(),
    }
}

#[test]
fn quarantine_capsule_inspection_pinpoints_first_divergence_deterministically() {
    let baseline = sample_baseline();
    let capsule = record(QUARANTINE_CAPSULE_RECORD_LABEL, vec![
        string(QUARANTINE_CAPSULE_SCHEMA_V1),
        string("actor-ledger"),
        string("node-c"),
        u64_value(2),
        u64_value(7),
        string("replay-divergence"),
        string("state hash mismatch"),
        string(DEFAULT_RUNTIME_REF),
        string(DEFAULT_TOOL_REF),
        string(&baseline.input_ref),
        string(&baseline.effect_request_ref),
        string(&baseline.effect_response_ref),
        string(&baseline.policy_decision_ref),
        string(&baseline.action_ref),
        string(&baseline.receipt_ref),
        string(&baseline.output_ref),
    ]);

    let inspection = inspect_quarantine_capsule_value(&capsule, &baseline).unwrap();
    assert_eq!(inspection.actor_id, "actor-ledger");
    assert_eq!(inspection.node_id, "node-c");
    assert_eq!(inspection.placement_epoch, 2);
    assert_eq!(inspection.failed_seq, 7);
    assert_eq!(inspection.first_divergence, ReplayDivergenceKind::StateHash);
    assert!(inspection.diagnostic_ref.starts_with("blake3:"));

    // Policy-decision mismatch reports PolicyDecision earlier in causal order than StateHash.
    let policy_capsule = record(QUARANTINE_CAPSULE_RECORD_LABEL, vec![
        string(QUARANTINE_CAPSULE_SCHEMA_V1),
        string("actor-trap"),
        string("node-b"),
        u64_value(1),
        u64_value(3),
        string("budget-exceeded"),
        string("fuel:observed=100001:limit=100000"),
        string(DEFAULT_RUNTIME_REF),
        string(DEFAULT_TOOL_REF),
        string(&baseline.input_ref),
        string(&baseline.effect_request_ref),
        string(&baseline.effect_response_ref),
        string(DEFAULT_TOOL_REF),
        string(&baseline.action_ref),
        string(&baseline.receipt_ref),
        string(&baseline.output_ref),
    ]);
    let policy_insp = inspect_quarantine_capsule_value(&policy_capsule, &baseline).unwrap();
    assert_eq!(policy_insp.first_divergence, ReplayDivergenceKind::PolicyDecision);
}

#[test]
fn forged_capsule_matching_self_reported_expected_and_actual_still_fails_against_trusted_baseline() {
    let baseline = sample_baseline();
    let forged = record(QUARANTINE_CAPSULE_RECORD_LABEL, vec![
        string(QUARANTINE_CAPSULE_SCHEMA_V1),
        string("actor-forged"),
        string("node-b"),
        u64_value(1),
        u64_value(5),
        string("replay-divergence"),
        string("forged-self-consistent"),
        string(DEFAULT_TOOL_REF),
        string(DEFAULT_TOOL_REF),
        string(&baseline.input_ref),
        string(&baseline.effect_request_ref),
        string(&baseline.effect_response_ref),
        string(&baseline.policy_decision_ref),
        string(&baseline.action_ref),
        string(&baseline.receipt_ref),
        string(&baseline.output_ref),
    ]);

    let wire = canonical_bytes(&forged).unwrap();
    let decoded = parse_canonical_bytes(&wire).unwrap();
    let insp = inspect_quarantine_capsule_value(&decoded, &baseline).unwrap();
    assert_eq!(insp.first_divergence, ReplayDivergenceKind::StateHash);
    assert_ne!(insp.first_divergence, ReplayDivergenceKind::None);

    let forged_expected = record(QUARANTINE_CAPSULE_RECORD_LABEL, vec![
        string(QUARANTINE_CAPSULE_SCHEMA_V1),
        string("actor-forged-2"),
        string("node-c"),
        u64_value(2),
        u64_value(6),
        string("actor-trap"),
        string("forged-expected"),
        string(DEFAULT_TOOL_REF),
        string(&baseline.after_state_ref),
        string(&baseline.input_ref),
        string(&baseline.effect_request_ref),
        string(&baseline.effect_response_ref),
        string(&baseline.policy_decision_ref),
        string(&baseline.action_ref),
        string(&baseline.receipt_ref),
        string(&baseline.output_ref),
    ]);
    let insp2 = inspect_quarantine_capsule_value(&forged_expected, &baseline).unwrap();
    assert_eq!(insp2.first_divergence, ReplayDivergenceKind::StateHash);
}
