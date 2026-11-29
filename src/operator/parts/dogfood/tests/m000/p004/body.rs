
    const OCTET_PLACEHOLDER: &str = "octet:external-clean-gate-required";
    const CAIRN_PLACEHOLDER: &str = "cairn:external-strict-validate-required";
    const FIXTURE_SPECS: [&str; 2] =
        [".cairn/specs/evidence-gates/spec.md", ".cairn/changes/example-change/specs/evidence-gates/spec.md"];
    const FIXTURE_CHANGE_DOCUMENT: &str = ".cairn/changes/example-change/tasks.md";
    const FIXTURE_SOURCES: [&str; 2] = ["src/main.rs", "src/octet/gate.rs"];
    const FIXTURE_POLICY: &[u8] = b"{\"policy\":\"cairn-default\"}";

    /// Root manifests of the workspace this test executable, the promoter, was built from.
    const PROMOTER_CARGO_MANIFEST: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml"));
    const PROMOTER_DYLINT_POLICY: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/dylint.toml"));

    /// A candidate tree plus the Octet and Cairn receipts a real gate and strict run would bind to it.
    struct CandidateFixture {
        path: std::path::PathBuf,
        root: cap_std::fs::Dir,
        spec_paths: Vec<String>,
        corpus: Vec<u8>,
        octet: Vec<u8>,
        cairn: Vec<u8>,
    }

    impl CandidateFixture {
        fn candidate(&self) -> ReleasePromotionCandidate<'_> {
            ReleasePromotionCandidate {
                root: &self.root,
                spec_paths: &self.spec_paths,
            }
        }

        fn write(&self, relative: &str, contents: &str) {
            let path = self.path.join(relative);
            std::fs::create_dir_all(path.parent().expect("parent")).expect("fixture dir");
            std::fs::write(path, contents).expect("fixture file");
        }

        /// A clean gate over this candidate's source closure for the Octet configuration of
        /// `config_root`'s root `Cargo.toml` and `dylint.toml`.
        fn gate_with_config(&self, config_root: &cap_std::fs::Dir) -> Vec<u8> {
            let gate = crate::octet_gate::synthetic_clean_octet_gate_receipt_for_candidate_for_tests(
                &self.corpus,
                &self.root,
                config_root,
            )
            .expect("candidate gate");
            crate::preserves_rail::to_text(&gate).expect("gate text").into_bytes()
        }
    }

    fn candidate_fixture(label: &str) -> CandidateFixture {
        let path = std::env::temp_dir().join(format!("molten-promotion-{label}-{}", std::process::id()));
        if path.exists() {
            std::fs::remove_dir_all(&path).expect("clear candidate root");
        }
        std::fs::create_dir_all(&path).expect("candidate root");
        let root = cap_std::fs::Dir::open_ambient_dir(&path, cap_std::ambient_authority()).expect("open candidate");
        let mut fixture = CandidateFixture {
            path,
            root,
            spec_paths: FIXTURE_SPECS.map(str::to_string).to_vec(),
            corpus: object_corpus_json().into_bytes(),
            octet: Vec::new(),
            cairn: Vec::new(),
        };
        for document in FIXTURE_SPECS.iter().chain(&[FIXTURE_CHANGE_DOCUMENT]) {
            fixture.write(document, &format!("# {document}\n"));
        }
        for source in FIXTURE_SOURCES {
            fixture.write(source, "fn main() {}\n");
        }
        fixture.write("Cargo.toml", PROMOTER_CARGO_MANIFEST);
        fixture.write("dylint.toml", PROMOTER_DYLINT_POLICY);
        fixture.octet = fixture.gate_with_config(&fixture.root);
        fixture.cairn = cairn_binding_bytes(&fixture, &cairn_receipt());
        fixture
    }

    fn object_corpus_json() -> String {
        format!(
            r#"{{"schema":"octet.function-object-corpus-receipt.v1","schema_version":1,"object_count":2,"source_paths":["src/main.rs","src/octet/gate.rs"],"object_set_hash":"b3:{}","pure_cache_blocked_count":2}}"#,
            "a".repeat(64)
        )
    }

    /// Receipt shape `cairn validate --root . --policy P --strict` emits, with its `receipt_hash`.
    fn cairn_receipt() -> serde_json::Value {
        let spec_substance = FIXTURE_SPECS
            .iter()
            .map(|path| serde_json::json!({"path": format!("./{path}"), "requirement_blocks": 1, "scenario_blocks": 1}))
            .collect::<Vec<_>>();
        let mut receipt = serde_json::json!({
            "valid": true, "issues": [], "change_issues": [], "spec_issues": [], "findings": [],
            "spec_findings": [], "substance_issues": [], "substance_findings": [],
            "cross_repo_evidence_issues": [], "cross_repo_dependencies": [],
            "spec_substance": spec_substance,
            "substance": [{"path": format!("./{FIXTURE_CHANGE_DOCUMENT}"), "kind": "tasks"}],
            "changes": 1, "specs_validated": FIXTURE_SPECS.len(), "policy": "cairn-default", "layout": "cairn",
            "policy_selection": {"blake3": crate::preserves_rail::content_ref_from_bytes(FIXTURE_POLICY)
                .trim_start_matches("blake3:"), "source": "explicit"},
        });
        rehash_cairn_receipt(&mut receipt);
        receipt["resolution"] = serde_json::json!({"valid": true, "selected": {"root": "."}});
        receipt
    }

    fn rehash_cairn_receipt(receipt: &mut serde_json::Value) {
        let object = receipt.as_object_mut().expect("receipt object");
        object.remove("receipt_hash");
        let resolution = object.remove("resolution");
        let hash = crate::pilot::digest::canonical_json_hash(receipt);
        let object = receipt.as_object_mut().expect("receipt object");
        object.insert("receipt_hash".to_string(), serde_json::Value::String(hash));
        if let Some(resolution) = resolution {
            object.insert("resolution".to_string(), resolution);
        }
    }

    fn cairn_binding_bytes(fixture: &CandidateFixture, receipt: &serde_json::Value) -> Vec<u8> {
        let json = serde_json::to_vec(receipt).expect("receipt json");
        let value = release_cairn_validation_value(&ReleaseCairnValidationInput {
            receipt_json: &json,
            policy_bytes: FIXTURE_POLICY,
            candidate_root: &fixture.root,
        })
        .expect("Cairn binding");
        crate::preserves_rail::to_text(&value).expect("binding text").into_bytes()
    }

    fn has_diagnostic(diagnostics: &[String], prefix: &str) -> bool {
        diagnostics.iter().any(|diagnostic| diagnostic.starts_with(prefix))
    }

    fn verify_cairn(fixture: &CandidateFixture, bytes: &[u8]) -> ReleasePromotionCairnEvidence {
        verify_release_promotion_cairn_receipt(bytes, &fixture.candidate()).expect("verify Cairn")
    }

    // r[verify molten.evidence_gates.release_promote_requires_canonical_receipts]
    #[test]
    fn strict_cairn_binding_over_the_candidate_contents_passes() {
        let fixture = candidate_fixture("cairn-pass");
        let evidence = verify_cairn(&fixture, &fixture.cairn);
        assert_eq!(evidence.decision, "pass", "{:?}", evidence.diagnostics);
        assert_eq!(evidence.declared_receipt_hash.as_deref(), cairn_receipt()["receipt_hash"].as_str());
        let binding = crate::preserves_rail::parse_text(std::str::from_utf8(&fixture.cairn).expect("text")).expect("value");
        assert_eq!(evidence.receipt_ref, crate::preserves_rail::canonical_hash(&binding).expect("ref"));
    }

    // r[verify molten.evidence_gates.release_promote_requires_canonical_receipts]
    #[test]
    fn stale_cairn_binding_from_a_tree_with_the_same_spec_paths_denies() {
        let fixture = candidate_fixture("cairn-stale");
        fixture.write(FIXTURE_SPECS[0], "# changed after validation\n");
        let stale = verify_cairn(&fixture, &fixture.cairn);
        assert_eq!(stale.decision, "deny");
        assert!(has_diagnostic(&stale.diagnostics, "cairn-validation-receipt-content-mismatch"));

        let fixture = candidate_fixture("cairn-stale-change");
        fixture.write(FIXTURE_CHANGE_DOCUMENT, "- [x] checked after validation\n");
        let stale = verify_cairn(&fixture, &fixture.cairn);
        assert_eq!(stale.decision, "deny");
        assert!(has_diagnostic(&stale.diagnostics, "cairn-validation-receipt-content-mismatch"));
    }

    // r[verify molten.evidence_gates.release_promote_requires_canonical_receipts]
    #[test]
    fn cairn_binding_without_hash_strict_mode_or_binding_denies() {
        let fixture = candidate_fixture("cairn-unbound");
        let mut unhashed = cairn_receipt();
        unhashed.as_object_mut().expect("object").remove("receipt_hash");
        let missing = verify_cairn(&fixture, &cairn_binding_bytes(&fixture, &unhashed));
        assert_eq!(missing.decision, "deny");
        assert!(has_diagnostic(&missing.diagnostics, "cairn-validation-receipt-missing-hash"));

        let lax = String::from_utf8(fixture.cairn.clone()).expect("text").replace("<mode \"strict\">", "<mode \"default\">");
        let lax = verify_cairn(&fixture, lax.as_bytes());
        assert_eq!(lax.decision, "deny");
        assert!(has_diagnostic(&lax.diagnostics, "cairn-validation-receipt-not-strict"));

        let bare = verify_cairn(&fixture, &serde_json::to_vec(&cairn_receipt()).expect("json"));
        assert_eq!(bare.decision, "deny");
        assert!(has_diagnostic(&bare.diagnostics, "cairn-validation-receipt-unbound"));

        let placeholder = verify_cairn(&fixture, CAIRN_PLACEHOLDER.as_bytes());
        assert_eq!(placeholder.decision, "deny");
        assert!(has_diagnostic(&placeholder.diagnostics, "cairn-validation-receipt-undecodable"));
        assert_eq!(placeholder.receipt_ref, crate::preserves_rail::content_ref_from_bytes(CAIRN_PLACEHOLDER.as_bytes()));
    }

    // r[verify molten.evidence_gates.release_promote_requires_canonical_receipts]
    #[test]
    fn forged_or_foreign_cairn_receipts_deny() {
        let fixture = candidate_fixture("cairn-forged");
        let mut forged = cairn_receipt();
        forged["policy"] = serde_json::json!("forged-policy");
        let forged = verify_cairn(&fixture, &cairn_binding_bytes(&fixture, &forged));
        assert_eq!(forged.decision, "deny");
        assert!(has_diagnostic(&forged.diagnostics, "cairn-validation-receipt-hash-mismatch"));

        let mut invalid = cairn_receipt();
        invalid["valid"] = serde_json::json!(false);
        invalid["issues"] = serde_json::json!(["change example-change: tasks.md missing"]);
        rehash_cairn_receipt(&mut invalid);
        let invalid = verify_cairn(&fixture, &cairn_binding_bytes(&fixture, &invalid));
        assert_eq!(invalid.decision, "deny");
        assert!(has_diagnostic(&invalid.diagnostics, "cairn-validation-receipt-not-valid"));

        let other = ReleasePromotionCandidate {
            root: &fixture.root,
            spec_paths: &[".cairn/specs/other/spec.md".to_string()],
        };
        let foreign = verify_release_promotion_cairn_receipt(&fixture.cairn, &other).expect("verify");
        assert_eq!(foreign.decision, "deny");
        assert!(has_diagnostic(&foreign.diagnostics, "cairn-validation-receipt-subject-mismatch"));
    }

    // r[verify molten.evidence_gates.release_promote_requires_canonical_receipts]
    fn assert_placeholder_evidence_promotion(
        case: &NixCase,
        signed_bundle_verify: &ReleaseEvidenceBundleVerifyReceipt,
        key: &SignedReceiptKey,
    ) {
        let input = PromotionInput {
            output_path: &case.output_root,
            bundle_verify_value: &signed_bundle_verify.value,
            source_evidence: "source:working-tree-reviewed",
            key,
            revocations: &[],
        };
        let fixture = candidate_fixture("promotion-placeholder");
        let placeholder =
            promotion_receipt_with_evidence(&input, &fixture, OCTET_PLACEHOLDER.as_bytes(), CAIRN_PLACEHOLDER.as_bytes());
        assert_eq!(placeholder.decision, "deny");
        assert!(placeholder.checks.iter().any(|(name, status)| name == "octet-evidence-bound" && status == "fail"));
        assert!(placeholder.checks.iter().any(|(name, status)| name == "cairn-evidence-bound" && status == "fail"));

        fixture.write(FIXTURE_SPECS[1], "# stale spec content\n");
        let stale = promotion_receipt_with_evidence(&input, &fixture, &fixture.octet, &fixture.cairn);
        assert_eq!(stale.decision, "deny");
        assert!(has_diagnostic(&stale.diagnostics, "cairn-validation-receipt-content-mismatch"));
        assert!(stale.checks.iter().any(|(name, status)| name == "octet-evidence-bound" && status == "pass"));
        assert_candidate_configuration_promotion(&input, &fixture);
    }

    /// A whole promotion of a candidate whose root `Cargo.toml` differs from the promoter's passes
    /// with that candidate's gate and denies with a gate for the promoter's own configuration.
    // r[verify molten.octet_source_gate_receipt_validation.spec.candidate_workspace_identity]
    fn assert_candidate_configuration_promotion(input: &PromotionInput<'_>, promoter: &CandidateFixture) {
        let candidate = candidate_fixture("promotion-candidate-config");
        candidate.write("Cargo.toml", &format!("{PROMOTER_CARGO_MANIFEST}\n# candidate-only manifest edit\n"));
        let own_gate = candidate.gate_with_config(&candidate.root);
        let own = promotion_receipt_with_evidence(input, &candidate, &own_gate, &candidate.cairn);
        assert_eq!(own.decision, "pass", "{:?}", own.diagnostics);
        let promoter_gate = candidate.gate_with_config(&promoter.root);
        let foreign = promotion_receipt_with_evidence(input, &candidate, &promoter_gate, &candidate.cairn);
        assert_eq!(foreign.decision, "deny");
        let stale = "octet-gate-receipt-denied: octet gate receipt config hash is stale";
        assert!(has_diagnostic(&foreign.diagnostics, stale), "{:?}", foreign.diagnostics);
    }

    fn promotion_receipt_with_evidence(
        input: &PromotionInput<'_>,
        fixture: &CandidateFixture,
        octet_gate_receipt: &[u8],
        cairn_validation_receipt: &[u8],
    ) -> ReleasePromotionGateReceipt {
        release_promotion_gate_receipt_value(&ReleasePromotionGateInput {
            output_path: input.output_path,
            bundle_verify_value: input.bundle_verify_value,
            source_evidence: input.source_evidence,
            octet_gate_receipt,
            octet_object_corpus: &fixture.corpus,
            cairn_validation_receipt,
            candidate: fixture.candidate(),
            signed_keys: std::slice::from_ref(input.key),
            signed_key_revocations: input.revocations,
            signed_trust_root: "release-root",
            signed_signer: Some("release-signer"),
            signed_key_ref: Some(&input.key.key_ref),
            signed_key_id: Some("release-key-1"),
        })
        .expect("promotion receipt")
    }
