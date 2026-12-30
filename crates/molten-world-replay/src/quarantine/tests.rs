use super::*;

fn digest(tag: &[u8]) -> String {
    format!("blake3:{}", blake3::hash(tag).to_hex())
}

#[test]
fn world_replay_assesses_quarantine_capsule_and_blocks_automatic_resume() {
    let expected = WorldReplayExpectedTurn {
        input_ref: digest(b"input"),
        effect_request_ref: digest(b"eff-req"),
        effect_response_ref: digest(b"eff-resp"),
        policy_decision_ref: digest(b"policy"),
        action_ref: digest(b"action"),
        receipt_ref: digest(b"receipt"),
        output_ref: digest(b"output"),
        after_state_ref: digest(b"state-expected"),
    };

    let capsule = molten_preserves_shell::record(QUARANTINE_CAPSULE_RECORD_LABEL, vec![
        molten_preserves_shell::string(QUARANTINE_CAPSULE_SCHEMA_V1),
        molten_preserves_shell::string("actor-ledger"),
        molten_preserves_shell::string("node-c"),
        molten_preserves_shell::u64_value(2),
        molten_preserves_shell::u64_value(4),
        molten_preserves_shell::string("replay-divergence"),
        molten_preserves_shell::string("failover replay diverged"),
        molten_preserves_shell::string(&expected.after_state_ref),
        molten_preserves_shell::string(digest(b"state-corrupt")),
        molten_preserves_shell::string(&expected.input_ref),
        molten_preserves_shell::string(&expected.effect_request_ref),
        molten_preserves_shell::string(&expected.effect_response_ref),
        molten_preserves_shell::string(&expected.policy_decision_ref),
        molten_preserves_shell::string(&expected.action_ref),
        molten_preserves_shell::string(&expected.receipt_ref),
        molten_preserves_shell::string(&expected.output_ref),
    ]);

    let assessment = assess_quarantine_replay_capsule(&capsule, &expected).unwrap();
    assert_eq!(assessment.first_divergence, QuarantineDivergenceStage::StateHash);
    assert!(!assessment.safe_to_resume);
    assert!(assessment.assessment_digest.starts_with("blake3:"));

    // Deterministic re-assessment yields identical digest.
    let assessment2 = assess_quarantine_replay_capsule(&capsule, &expected).unwrap();
    assert_eq!(assessment, assessment2);

    // Forged capsule claiming expected_state_ref == actual_state_ref != trusted baseline fails closed.
    let forged_ref = digest(b"forged-state");
    let forged = molten_preserves_shell::record(QUARANTINE_CAPSULE_RECORD_LABEL, vec![
        molten_preserves_shell::string(QUARANTINE_CAPSULE_SCHEMA_V1),
        molten_preserves_shell::string("actor-ledger"),
        molten_preserves_shell::string("node-c"),
        molten_preserves_shell::u64_value(2),
        molten_preserves_shell::u64_value(5),
        molten_preserves_shell::string("replay-divergence"),
        molten_preserves_shell::string("forged"),
        molten_preserves_shell::string(&forged_ref),
        molten_preserves_shell::string(&forged_ref),
        molten_preserves_shell::string(&expected.input_ref),
        molten_preserves_shell::string(&expected.effect_request_ref),
        molten_preserves_shell::string(&expected.effect_response_ref),
        molten_preserves_shell::string(&expected.policy_decision_ref),
        molten_preserves_shell::string(&expected.action_ref),
        molten_preserves_shell::string(&expected.receipt_ref),
        molten_preserves_shell::string(&expected.output_ref),
    ]);
    let wire = molten_preserves_shell::canonical_bytes(&forged).unwrap();
    let decoded = molten_preserves_shell::parse_canonical_bytes(&wire).unwrap();
    let forged_assessment = assess_quarantine_replay_capsule(&decoded, &expected).unwrap();
    assert_eq!(forged_assessment.first_divergence, QuarantineDivergenceStage::StateHash);
    assert!(!forged_assessment.safe_to_resume);
}
