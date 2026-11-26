
    #[test]
    fn missing_authority_preflight_denies_commit() {
        let input = AdmissionChainInput {
            operation: ResourceOperation::Update,
            resource_ref: ref_for("resource"),
            candidate_ref: ref_for("candidate"),
            envelope_decode_passed: Some(PhaseEvidence { evidence_refs: vec![ref_for("env")] }),
            schema_validation_passed: Some(PhaseEvidence { evidence_refs: vec![ref_for("schema")] }),
            authority_preflight_passed: None,
            defaulting_evidence: None,
            mutation_evidence: None,
            final_validation_passed: Some(PhaseEvidence { evidence_refs: vec![ref_for("final")] }),
            policy_evidence_gates: vec![ref_for("policy")],
        };
        let result = evaluate_admission_chain(&input);
        assert!(!result.pass, "missing authority preflight should deny");
        assert_eq!(result.phase_results[2].decision, PhaseDecision::Deny);
        for phase_result in &result.phase_results[3..] {
            assert_eq!(phase_result.decision, PhaseDecision::Skip);
        }
    }

    #[test]
    fn missing_mutation_evidence_for_create_denies() {
        let input = AdmissionChainInput {
            operation: ResourceOperation::Create,
            resource_ref: ref_for("resource"),
            candidate_ref: ref_for("candidate"),
            envelope_decode_passed: Some(PhaseEvidence { evidence_refs: vec![ref_for("env")] }),
            schema_validation_passed: Some(PhaseEvidence { evidence_refs: vec![ref_for("schema")] }),
            authority_preflight_passed: Some(PhaseEvidence { evidence_refs: vec![ref_for("authority")] }),
            defaulting_evidence: None,
            mutation_evidence: None,
            final_validation_passed: Some(PhaseEvidence { evidence_refs: vec![ref_for("final")] }),
            policy_evidence_gates: vec![ref_for("policy")],
        };
        let result = evaluate_admission_chain(&input);
        assert!(!result.pass, "missing mutation evidence for create should deny");
    }
