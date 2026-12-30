//! Positive and negative fixture tests for the `self_referential_pubkey_verification` static
//! Octet rule.
// r[verify molten.trust.octet_ban_self_referential_pubkey_verify]

use super::*;

#[test]
fn octet_rule_rejects_direct_payload_pubkey_signature_verification() {
    let fixture = r#"
        #[derive(serde::Deserialize)]
        pub struct SourceGateTrustPayload {
            pub pubkey: [u8; 32],
            pub body: Vec<u8>,
            pub signature: Vec<u8>,
        }

        pub fn verify_untrusted(raw: &[u8]) -> Result<(), String> {
            let payload: SourceGateTrustPayload = serde_json::from_slice(raw).map_err(|e| e.to_string())?;
            verify_signature(&payload.pubkey, &payload.body, &payload.signature)
        }
    "#;

    let report = scan_rust_sources_for_self_referential_pubkey(&[("fixtures/bad_direct.rs", fixture)]);
    assert_eq!(report.decision, "deny");
    assert_eq!(report.findings.len(), 1);
    let finding = &report.findings[0];
    assert_eq!(finding.rule, SELF_REFERENTIAL_PUBKEY_VERIFY_RULE);
    assert_eq!(finding.file, "fixtures/bad_direct.rs");
    assert_eq!(finding.symbol, "verify_untrusted");
    assert!(finding.remediation.contains("PinnedTrustRoot"));
    assert!(report.diagnostics[0].contains("PinnedTrustRoot"));
    assert!(report.diagnostics[0].contains("self_referential_pubkey_verification"));
}

#[test]
fn octet_rule_rejects_aliased_destructured_and_self_method_pubkey_verification() {
    let aliased_fixture = r#"
        #[derive(Deserialize)]
        struct UntrustedDoc {
            ed25519_public_key: [u8; 32],
            signature: [u8; 64],
            body: Vec<u8>,
        }

        fn bad_alias(doc: &UntrustedDoc) -> Result<(), ()> {
            let vk = VerifyingKey::from_bytes(&doc.ed25519_public_key)?;
            vk.verify_strict(&doc.body, &doc.signature)
        }

        fn bad_destructure(raw: &[u8]) -> Result<(), ()> {
            let doc: UntrustedDoc = serde_json::from_slice(raw)?;
            let UntrustedDoc { ed25519_public_key, body, signature } = doc;
            verify_ed25519_strict(&ed25519_public_key, &body, &signature)
        }

        impl UntrustedDoc {
            fn verify_self_signed(&self) -> Result<(), ()> {
                let key = parse_verifying_key_id(&self.ed25519_public_key)?;
                key.verify(&self.body, &self.signature)
            }
        }
    "#;

    let report = scan_rust_sources_for_self_referential_pubkey(&[("fixtures/bad_variants.rs", aliased_fixture)]);
    assert_eq!(report.decision, "deny");
    assert_eq!(report.findings.len(), 3, "findings: {:?}", report.findings);
    let symbols: Vec<&str> = report.findings.iter().map(|f| f.symbol.as_str()).collect();
    assert_eq!(symbols, vec!["bad_alias", "bad_destructure", "UntrustedDoc::verify_self_signed"]);
}

#[test]
fn octet_rule_rejects_pinned_root_constructor_wrapping_untrusted_payload_pubkey() {
    let bypass_fixture = r#"
        #[derive(serde::Deserialize)]
        struct UntrustedDoc {
            ed25519_public_key: [u8; 32],
            body: Vec<u8>,
            signature: Vec<u8>,
        }

        fn inline_wrap_bypass(doc: &UntrustedDoc) -> Result<(), ()> {
            verify(&PinnedTrustRoot::from_compiled_anchor("x", &doc.ed25519_public_key)?, &doc.body, &doc.signature)
        }

        fn bound_wrap_bypass(raw: &[u8], verifier: &impl TrustSignatureVerifier) -> Result<(), ()> {
            let doc: UntrustedDoc = serde_json::from_slice(raw)?;
            let forged_root = PinnedTrustRoot::from_compiled_anchor("x", &doc.ed25519_public_key)?;
            noble_admit_core::verify_source_gate_trust_envelope(raw, &forged_root, verifier)?;
            Ok(())
        }
    "#;

    let report = scan_rust_sources_for_self_referential_pubkey(&[("fixtures/bad_ctor_bypass.rs", bypass_fixture)]);
    assert_eq!(report.decision, "deny");
    assert!(
        report.findings.iter().any(|f| f.symbol == "inline_wrap_bypass"),
        "expected inline_wrap_bypass finding, got: {:?}",
        report.findings
    );
    assert!(
        report.findings.iter().any(|f| f.symbol == "bound_wrap_bypass"),
        "expected bound_wrap_bypass finding, got: {:?}",
        report.findings
    );
}

#[test]
fn octet_rule_rejects_box_leak_to_static_pinned_trust_root() {
    let leak_fixture = r#"
        fn bound_box_leak_bypass(runtime_key: [u8; 32], raw: &[u8], verifier: &impl TrustSignatureVerifier) -> Result<(), ()> {
            let leaked: &'static [u8; 32] = Box::leak(Box::new(runtime_key));
            let forged = PinnedTrustRoot::from_compiled_anchor("forged", leaked)?;
            noble_admit_core::verify_source_gate_trust_envelope(raw, &forged, verifier)?;
            Ok(())
        }

        fn inline_box_leak_bypass(runtime_key: [u8; 32]) -> Result<(), ()> {
            let _ = PinnedTrustRoot::from_compiled_anchor("forged", Box::leak(Box::new(runtime_key)))?;
            Ok(())
        }

        fn turbofish_box_leak_bypass(runtime_key: [u8; 32]) -> Result<(), ()> {
            let leaked = Box::leak::<[u8; 32]>(Box::new(runtime_key));
            let _ = PinnedTrustRoot::from_compiled_anchor("forged", leaked)?;
            Ok(())
        }
    "#;

    let report = scan_rust_sources_for_self_referential_pubkey(&[("fixtures/bad_box_leak.rs", leak_fixture)]);
    assert_eq!(report.decision, "deny");
    for expected in [
        "bound_box_leak_bypass",
        "inline_box_leak_bypass",
        "turbofish_box_leak_bypass",
    ] {
        assert!(
            report.findings.iter().any(|f| f.symbol == expected),
            "expected `{expected}` finding, got: {:?}",
            report.findings
        );
    }
}

#[test]
fn octet_rule_passes_pinned_trust_root_noble_admit_core_and_ignores_comments_and_strings() {
    let clean_fixture = r##"
        // Regression note: never do verify_signature(&payload.pubkey, &payload.body, &payload.signature)
        /* Block comment: /* nested */ payload.pubkey.verify_strict(...) */
        const DOC_EXAMPLE: &str = "verify_signature(&payload.pubkey, &payload.body, &payload.signature)";
        const RAW_EXAMPLE: &str = r#"let vk = VerifyingKey::from_bytes(&doc.public_key)?; vk.verify_strict(a, b);"#;

        pub fn verify_source_gate_prod(
            envelope_bytes: &[u8],
            pinned_root: &PinnedTrustRoot,
            verifier: &impl TrustSignatureVerifier,
        ) -> Result<AdmittedSourceGateTrust, NobleAdmitError> {
            noble_admit_core::verify_source_gate_trust_envelope(envelope_bytes, pinned_root, verifier)
        }

        pub fn verify_with_pinned_allowlist(
            raw: &[u8],
            allowlist: &PinnedEd25519Allowlist,
        ) -> Result<(), ()> {
            let parsed: MantleTrust = serde_json::from_slice(raw)?;
            let pinned_key = allowlist.lookup(&parsed.ed25519_public_key)?;
            pinned_key.verify_strict(b"msg", &parsed.signature_hex)
        }
    "##;

    let report = scan_rust_sources_for_self_referential_pubkey(&[("fixtures/clean_pinned.rs", clean_fixture)]);
    assert_eq!(report.decision, "pass", "unexpected findings: {:?}", report.diagnostics);
    assert!(report.findings.is_empty());
    assert!(report.diagnostics.is_empty());
}

#[test]
fn octet_directory_scan_catches_bad_fixture_and_passes_clean_directory() {
    let root_path = std::env::temp_dir().join(format!(
        "molten-octet-selfref-test-{}-{}",
        std::process::id(),
        blake3::hash(b"self-ref-dir-scan").to_hex()
    ));
    if root_path.exists() {
        fs::remove_dir_all(&root_path).expect("remove stale fixture dir");
    }
    fs::create_dir_all(root_path.join("src")).expect("create fixture dir");

    let clean_src = r#"
        pub fn admit(bytes: &[u8], root: &PinnedTrustRoot, verifier: &impl TrustSignatureVerifier) {
            let _ = noble_admit_core::verify_source_gate_trust_envelope(bytes, root, verifier);
        }
    "#;
    fs::write(root_path.join("src/clean.rs"), clean_src).expect("write clean.rs");

    let dir = cap_std::fs::Dir::open_ambient_dir(&root_path, cap_std::ambient_authority()).expect("open dir");
    let clean_report = scan_directory_for_self_referential_pubkey(&dir).expect("scan clean dir");
    assert_eq!(clean_report.decision, "pass");
    assert_eq!(clean_report.files_scanned, 1);

    let bad_src = r#"
        #[derive(serde::Deserialize)]
        struct BadTrust { pubkey: [u8; 32], sig: [u8; 64] }
        pub fn bad_verify(raw: &[u8]) {
            let trust: BadTrust = serde_json::from_slice(raw).expect("json");
            verify_signature(&trust.pubkey, b"msg", &trust.sig);
        }
    "#;
    fs::write(root_path.join("src/bad.rs"), bad_src).expect("write bad.rs");

    let bad_report = scan_directory_for_self_referential_pubkey(&dir).expect("scan bad dir");
    assert_eq!(bad_report.decision, "deny");
    assert_eq!(bad_report.files_scanned, 2);
    assert_eq!(bad_report.findings.len(), 1);
    assert_eq!(bad_report.findings[0].file, "src/bad.rs");

    fs::remove_dir_all(&root_path).expect("cleanup fixture dir");
}

#[test]
fn octet_rule_fails_closed_when_lexer_or_parser_bounds_are_exceeded() {
    let oversized_tokens = ";".repeat(1_048_577);
    let token_report =
        scan_rust_sources_for_self_referential_pubkey(&[("fixtures/oversized_tokens.rs", &oversized_tokens)]);
    assert_eq!(token_report.decision, "deny");
    assert!(!token_report.findings.is_empty());
    assert!(
        token_report.findings[0].offending_expression.contains("lexed_tokens"),
        "expected lexed_tokens bound diagnostic, got: {:?}",
        token_report.findings[0]
    );

    let oversized_fns = "fn f(){}".repeat(8_193);
    let fn_report = scan_rust_sources_for_self_referential_pubkey(&[("fixtures/oversized_fns.rs", &oversized_fns)]);
    assert_eq!(fn_report.decision, "deny");
    assert!(!fn_report.findings.is_empty());
    assert!(
        fn_report.findings[0].offending_expression.contains("parsed_functions"),
        "expected parsed_functions bound diagnostic, got: {:?}",
        fn_report.findings[0]
    );

    let oversized_stmts = format!("fn big() {{ {} }}", ";".repeat(4_097));
    let stmt_report =
        scan_rust_sources_for_self_referential_pubkey(&[("fixtures/oversized_stmts.rs", &oversized_stmts)]);
    assert_eq!(stmt_report.decision, "deny");
    assert!(!stmt_report.findings.is_empty());
    assert!(
        stmt_report.findings[0].offending_expression.contains("top_level_parts"),
        "expected top_level_parts bound diagnostic, got: {:?}",
        stmt_report.findings[0]
    );

    let oversized_bindings = format!("fn big() {{ let ({}) = x; }}", "a,".repeat(257));
    let bind_report =
        scan_rust_sources_for_self_referential_pubkey(&[("fixtures/oversized_bindings.rs", &oversized_bindings)]);
    assert_eq!(bind_report.decision, "deny");
    assert!(!bind_report.findings.is_empty());
    assert!(
        bind_report.findings[0].offending_expression.contains("bound_identifiers"),
        "expected bound_identifiers bound diagnostic, got: {:?}",
        bind_report.findings[0]
    );
}

#[test]
fn octet_rule_passes_production_noble_admit_core_verifier_with_zero_findings() {
    let noble_dir =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../molten-capability-authority-core/src/noble_admit_core");
    if let Ok(dir) = cap_std::fs::Dir::open_ambient_dir(&noble_dir, cap_std::ambient_authority()) {
        let report = scan_directory_for_self_referential_pubkey(&dir).expect("scan noble_admit_core");
        assert_eq!(report.decision, "pass", "unexpected findings: {:?}", report.diagnostics);
        assert!(report.findings.is_empty());
        assert!(report.files_scanned >= 5, "expected all noble_admit_core source files scanned");
        for file in ["verify.rs", "pinned_root.rs", "envelope.rs"] {
            let src = dir.read_to_string(file).expect("read noble_admit_core source");
            assert!(!src.contains("#[allow("), "{file} must have zero suppression annotations");
        }
    }
}
