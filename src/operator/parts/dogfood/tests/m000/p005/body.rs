    // Octet source-closure and decision readback tests; fixtures live in tests/m000/p004.
    // r[verify molten.evidence_gates.release_promote_requires_canonical_receipts]
    #[test]
    fn octet_gate_receipt_binds_the_candidate_source_closure() {
        let subject = dogfood_ref("promotion-subject").expect("subject");
        let fixture = candidate_fixture("octet-closure");
        let verify = |octet: &[u8], corpus: &[u8]| {
            verify_release_promotion_octet_receipt(octet, corpus, &subject, &fixture.root).expect("verify")
        };
        let clean = verify(&fixture.octet, &fixture.corpus);
        assert_eq!(clean.decision, "pass", "{:?}", clean.diagnostics);
        crate::preserves_rail::validate_content_ref(&clean.validation_ref).expect("validation ref");

        fixture.write("src/main.rs", "fn main() { changed_after_gate(); }\n");
        let changed = verify(&fixture.octet, &fixture.corpus);
        assert_eq!(changed.decision, "deny", "an earlier gate must not admit a changed src/main.rs");
        assert!(has_diagnostic(&changed.diagnostics, "octet-source-closure-mismatch"));
        assert_ne!(changed.source_closure_ref, clean.source_closure_ref);

        let other_corpus = object_corpus_json().replace("\"object_count\":2", "\"object_count\":3");
        let foreign = verify(&fixture.octet, other_corpus.as_bytes());
        assert_eq!(foreign.decision, "deny");
        assert!(has_diagnostic(&foreign.diagnostics, "octet-object-corpus-mismatch"));
    }

    /// Promotion validates the Octet configuration of the candidate root it names: a closure-matching
    /// receipt passes although the candidate's root manifests differ from the promoting binary's, and
    /// a receipt for any other configuration, the promoter's own included, denies.
    // r[verify molten.octet_source_gate_receipt_validation.spec.candidate_workspace_identity]
    #[test]
    fn octet_gate_receipt_binds_the_candidate_configuration_not_the_promoters() {
        let subject = dogfood_ref("promotion-subject").expect("subject");
        let fixture = candidate_fixture("octet-candidate-config");
        let promoter = candidate_fixture("octet-promoter-config");
        let third = candidate_fixture("octet-third-config");
        fixture.write("Cargo.toml", &format!("{PROMOTER_CARGO_MANIFEST}\n# candidate-only manifest edit\n"));
        fixture.write("dylint.toml", &format!("{PROMOTER_DYLINT_POLICY}\n# candidate-only lint policy edit\n"));
        third.write("Cargo.toml", &format!("{PROMOTER_CARGO_MANIFEST}\n# third configuration\n"));
        let verify = |config_root: &cap_std::fs::Dir| {
            let octet = fixture.gate_with_config(config_root);
            verify_release_promotion_octet_receipt(&octet, &fixture.corpus, &subject, &fixture.root).expect("verify")
        };

        let candidate = verify(&fixture.root);
        assert_eq!(candidate.decision, "pass", "{:?}", candidate.diagnostics);

        for (label, other) in [("third", &third.root), ("promoter", &promoter.root)] {
            let denied = verify(other);
            assert_eq!(denied.decision, "deny", "a {label}-configuration receipt must not promote the candidate");
            let stale = "octet-gate-receipt-denied: octet gate receipt config hash is stale";
            assert!(has_diagnostic(&denied.diagnostics, stale), "{:?}", denied.diagnostics);
            let has_closure_mismatch = has_diagnostic(&denied.diagnostics, "octet-source-closure-mismatch");
            assert!(!has_closure_mismatch, "only the configuration differs: {:?}", denied.diagnostics);
        }
    }

    // r[verify molten.evidence_gates.release_promote_requires_canonical_receipts]
    #[test]
    fn octet_placeholder_and_fixture_gates_deny() {
        let subject = dogfood_ref("promotion-subject").expect("subject");
        let fixture = candidate_fixture("octet-placeholder");
        let verify = |octet: &[u8]| {
            verify_release_promotion_octet_receipt(octet, &fixture.corpus, &subject, &fixture.root).expect("verify")
        };
        let placeholder = verify(OCTET_PLACEHOLDER.as_bytes());
        assert_eq!(placeholder.decision, "deny");
        assert!(has_diagnostic(&placeholder.diagnostics, "octet-gate-receipt-"));

        let gate = crate::octet_gate::UnqualifiedFixtureGate::new("dogfood:local-node").expect("fixture");
        let gate = verify(crate::preserves_rail::to_text(gate.value()).expect("text").as_bytes());
        assert_eq!(gate.decision, "deny");
        assert!(has_diagnostic(&gate.diagnostics, "octet-gate-receipt-denied"));

        let unbound = crate::octet_gate::synthetic_clean_octet_gate_receipt_for_tests().expect("unbound gate");
        let unbound = verify(crate::preserves_rail::to_text(&unbound).expect("text").as_bytes());
        assert_eq!(unbound.decision, "deny", "a gate that binds no candidate corpus cannot promote it");
        assert!(has_diagnostic(&unbound.diagnostics, "octet-object-corpus-mismatch"));

        let binary = verify(&[0xff, 0xfe, 0x00]);
        assert_eq!(binary.decision, "deny");
        assert!(has_diagnostic(&binary.diagnostics, "octet-gate-receipt-undecodable"));
    }

    // r[verify molten.evidence_gates.flake_checks_canonical_non_circular]
    #[test]
    fn decision_readback_uses_canonical_receipt_not_rendered_summary() {
        let case = build_nix_case();
        let readback = operator_dogfood_decision(&case.bundle_verify.value).expect("bundle verify readback");
        assert_eq!(readback.kind, "release-evidence-bundle-verify-receipt");
        assert_eq!(readback.decision, case.bundle_verify.decision);
        assert_eq!(readback.receipt_ref, case.bundle_verify.receipt_ref);
        let rendered = operator_dogfood_summary(&case.bundle_verify.value).expect("summary");
        assert!(rendered.contains("decision="));
        let report = operator_dogfood_decision(&case.run.report_value).expect("report");
        assert_eq!(report.kind, "dogfood-report");
        assert!(operator_dogfood_decision(&case.bundle).is_err(), "a bundle carries no decision");
    }

