
    #[test]
    fn empty_resource_type_denies() {
        let identity = ResourceIdentity {
            resource_type: "".to_string(),
            scope_ref: ref_for("scope"),
            scoped_name: "my-service".to_string(),
        };
        assert!(identity.validate().is_err());
    }

    #[test]
    fn invalid_scope_ref_denies() {
        let identity = ResourceIdentity {
            resource_type: "molten.test.v1".to_string(),
            scope_ref: "not-a-content-ref".to_string(),
            scoped_name: "my-service".to_string(),
        };
        assert!(identity.validate().is_err());
    }

    #[test]
    fn invalid_scoped_name_denies() {
        let identity = ResourceIdentity {
            resource_type: "molten.test.v1".to_string(),
            scope_ref: ref_for("scope"),
            scoped_name: "UPPERCASE-INVALID".to_string(),
        };
        assert!(identity.validate().is_err());
    }

    // --- Admission chain resource gates ---

    #[test]
    fn admitted_resource_update_records_every_phase() {
        let input = AdmissionChainInput {
            operation: ResourceOperation::Update,
            resource_ref: ref_for("resource"),
            candidate_ref: ref_for("candidate"),
            envelope_decode_passed: Some(PhaseEvidence { evidence_refs: vec![ref_for("env")] }),
            schema_validation_passed: Some(PhaseEvidence { evidence_refs: vec![ref_for("schema")] }),
            authority_preflight_passed: Some(PhaseEvidence { evidence_refs: vec![ref_for("authority")] }),
            defaulting_evidence: Some(MutationEvidence {
                rule_ref: ref_for("default-rule"),
                pre_mutation_ref: ref_for("pre-default"),
                post_mutation_ref: ref_for("post-default"),
            }),
            mutation_evidence: Some(MutationEvidence {
                rule_ref: ref_for("mut-rule"),
                pre_mutation_ref: ref_for("pre-mut"),
                post_mutation_ref: ref_for("post-mut"),
            }),
            final_validation_passed: Some(PhaseEvidence { evidence_refs: vec![ref_for("final")] }),
            policy_evidence_gates: vec![ref_for("policy")],
        };

        let result = evaluate_admission_chain(&input);
        assert!(result.pass, "admission chain should pass for valid input");
        assert_eq!(result.phase_results.len(), 8);
        assert!(result.commit_plan_ref.is_some(), "commit plan ref should be generated");
    }

    #[test]
    fn status_operation_defaulting_and_mutation_skipped() {
        let input = AdmissionChainInput {
            operation: ResourceOperation::Status,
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
        assert!(result.pass);
        assert_eq!(result.phase_results[3].decision, PhaseDecision::Skip);
        assert_eq!(result.phase_results[4].decision, PhaseDecision::Skip);
    }
