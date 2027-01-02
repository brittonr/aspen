use super::*;

fn receipt_value() -> IoValue {
    molten_preserves_shell::parse_text("<gate-receipt-placeholder \"ok\">").expect("parse receipt")
}

fn canonical_hash(value: &IoValue) -> Result<String> {
    molten_preserves_shell::canonical_hash(value)
}

#[test]
fn signed_receipt_verification_rejects_wrong_purpose_and_key() {
    let receipt = receipt_value();
    let signed = sign_receipt(&SignReceiptInput {
        receipt: &receipt,
        signer: "local",
        purpose: PASS_EVIDENCE_PURPOSE,
        trust_root: "root",
        key: "key",
        parents: &[],
    })
    .expect("sign receipt");
    let verified = verify_signed_receipt(&signed, &ReceiptVerificationScope {
        required_purpose: PASS_EVIDENCE_PURPOSE,
        trust_root: "root",
        key: "key",
    })
    .expect("verify receipt");
    assert_eq!(verified.subject_ref, canonical_hash(&receipt).expect("subject ref"));
    let wrong_purpose = verify_signed_receipt(&signed, &ReceiptVerificationScope {
        required_purpose: "diagnostic",
        trust_root: "root",
        key: "key",
    })
    .expect_err("wrong purpose");
    assert!(wrong_purpose.to_string().contains("purpose"));
    let wrong_key = verify_signed_receipt(&signed, &ReceiptVerificationScope {
        required_purpose: PASS_EVIDENCE_PURPOSE,
        trust_root: "root",
        key: "wrong",
    })
    .expect_err("wrong key");
    assert!(wrong_key.to_string().contains("signature verification failed"));
    let wrong_signer = verify_signed_receipt_with_policy(&signed, &VerifySignedReceiptPolicy {
        required_purpose: PASS_EVIDENCE_PURPOSE,
        trust_root: "root",
        key: "key",
        expected_signer: Some("other-signer"),
        expected_subject_ref: None,
    })
    .expect_err("wrong signer");
    assert!(wrong_signer.to_string().contains("signer"));
    let wrong_subject = verify_signed_receipt_with_policy(&signed, &VerifySignedReceiptPolicy {
        required_purpose: PASS_EVIDENCE_PURPOSE,
        trust_root: "root",
        key: "key",
        expected_signer: Some("local"),
        expected_subject_ref: Some("blake3:wrong-subject"),
    })
    .expect_err("wrong subject");
    assert!(wrong_subject.to_string().contains("subject ref"));
}

#[test]
fn signed_receipt_keyring_enforces_current_unrevoked_keys() {
    let receipt = receipt_value();
    let signed = sign_receipt(&SignReceiptInput {
        receipt: &receipt,
        signer: "release-signer",
        purpose: PASS_EVIDENCE_PURPOSE,
        trust_root: "release-root",
        key: "release-key",
        parents: &[],
    })
    .expect("sign receipt");
    let key_value = signed_receipt_key_value(&SignedReceiptKeyInput {
        key_id: "release-key-1",
        signer: "release-signer",
        trust_root: "release-root",
        key: "release-key",
        generation: 1,
        predecessor_ref: None,
    })
    .expect("key value");
    let key = parse_signed_receipt_key(&key_value).expect("parse key");
    let verified = verify_signed_receipt_with_keyring_policy(&signed, &VerifySignedReceiptKeyringPolicy {
        required_purpose: PASS_EVIDENCE_PURPOSE,
        trust_root: "release-root",
        expected_signer: Some("release-signer"),
        expected_subject_ref: Some(&canonical_hash(&receipt).expect("receipt ref")),
        required_key_ref: Some(&key.key_ref),
        required_key_id: Some("release-key-1"),
        keys: std::slice::from_ref(&key),
        revocations: &[],
    })
    .expect("verify with keyring");
    assert_eq!(verified.key_ref, key.key_ref);
    let revocation_value = signed_receipt_key_revocation_value(&SignedReceiptKeyRevocationInput {
        key: &key,
        reason: "compromised",
        superseded_by: None,
    })
    .expect("revocation value");
    let revocation = parse_signed_receipt_key_revocation(&revocation_value).expect("parse revocation");
    let revoked = verify_signed_receipt_with_keyring_policy(&signed, &VerifySignedReceiptKeyringPolicy {
        required_purpose: PASS_EVIDENCE_PURPOSE,
        trust_root: "release-root",
        expected_signer: Some("release-signer"),
        expected_subject_ref: None,
        required_key_ref: Some(&key.key_ref),
        required_key_id: Some("release-key-1"),
        keys: std::slice::from_ref(&key),
        revocations: std::slice::from_ref(&revocation),
    })
    .expect_err("revoked key denies");
    assert!(revoked.to_string().contains("revoked"));
}

/// The kernel's signed envelope is byte-identical to the envelope the shell built with the rail's
/// `IOValue` builders before the extraction.
// r[verify molten.evidence_gates.no_std_evidence_proof_kernel]
#[test]
fn signed_receipt_bytes_match_the_rail_encoding() {
    let receipt = receipt_value();
    let parents = vec!["blake3:parent".to_string()];
    let signed = sign_receipt(&SignReceiptInput {
        receipt: &receipt,
        signer: "local",
        purpose: PASS_EVIDENCE_PURPOSE,
        trust_root: "root",
        key: "key",
        parents: &parents,
    })
    .expect("sign receipt");
    let mut material = molten_preserves_shell::canonical_bytes(&receipt).expect("receipt bytes");
    material.extend_from_slice(b"local\0pass-evidence\0root\0key");
    let check = |name: &str| record("check", vec![string(name), string("pass")]);
    let expected = record("signed-receipt-v1", vec![
        string(molten_preserves_shell::EVIDENCE_SIGNED_RECEIPT_SCHEMA),
        record("subject", vec![string(canonical_hash(&receipt).expect("subject")), receipt.clone()]),
        record("signer", vec![string("local"), string(PASS_EVIDENCE_PURPOSE), string("root")]),
        record("algorithm", vec![string(SIGNATURE_ALGORITHM)]),
        record("signature", vec![string(molten_preserves_shell::content_ref_from_bytes(&material))]),
        record("parents", vec![sequence(vec![string("blake3:parent")])]),
        record("checks", vec![sequence(vec![
            check("subject-ref-binding"),
            check("signature-covers-canonical-receipt"),
            check("parent-receipt-refs"),
            check("signed-receipt-is-evidence-only"),
        ])]),
    ]);
    assert_eq!(
        molten_preserves_shell::canonical_bytes(&signed).expect("kernel bytes"),
        molten_preserves_shell::canonical_bytes(&expected).expect("rail bytes")
    );
}

fn optional_ref_value(reference: Option<&str>) -> IoValue {
    reference.map_or_else(|| record("none", Vec::new()), |value| record("some", vec![string(value)]))
}

fn pass(name: &str) -> IoValue {
    record("check", vec![string(name), string("pass")])
}

/// The kernel's key and key-revocation records are byte-identical to the records the shell built
/// with the rail's `IOValue` builders at `bf7851dcd`, so their `key_ref` and `revocation_ref`
/// identities are unchanged.
// r[verify molten.evidence_gates.no_std_evidence_proof_kernel]
#[test]
fn signed_receipt_key_and_revocation_bytes_match_the_rail_encoding() {
    let predecessor = canonical_hash(&string("predecessor")).expect("predecessor ref");
    for predecessor_ref in [None, Some(predecessor.as_str())] {
        let input = SignedReceiptKeyInput {
            key_id: "release-key-2",
            signer: "release-signer",
            trust_root: "release-root",
            key: "release-key",
            generation: 2,
            predecessor_ref,
        };
        let key_value = signed_receipt_key_value(&input).expect("key value");
        let rail_key = record("signed-receipt-key-v1", vec![
            string(molten_preserves_shell::EVIDENCE_SIGNED_RECEIPT_KEY_SCHEMA),
            record("identity", vec![
                string("release-key-2"),
                string("release-signer"),
                string("release-root"),
            ]),
            record("verification-key", vec![string(SIGNATURE_ALGORITHM), string("release-key")]),
            record("status", vec![
                string(SIGNED_RECEIPT_KEY_STATUS_CURRENT),
                molten_preserves_shell::u64_value(2),
            ]),
            record("predecessor", vec![optional_ref_value(predecessor_ref)]),
            record("checks", vec![sequence(vec![
                pass("key-id-bound"),
                pass("key-material-bound"),
                pass("key-record-is-evidence-only"),
            ])]),
        ]);
        assert_eq!(
            molten_preserves_shell::canonical_bytes(&key_value).expect("kernel key bytes"),
            molten_preserves_shell::canonical_bytes(&rail_key).expect("rail key bytes")
        );
        let key = parse_signed_receipt_key(&key_value).expect("parse key");
        assert_eq!(key.key_ref, canonical_hash(&rail_key).expect("rail key ref"));
        assert_revocation_matches_the_rail_encoding(&key, predecessor_ref);
    }
}

fn assert_revocation_matches_the_rail_encoding(key: &SignedReceiptKey, superseded_by: Option<&str>) {
    let revocation_value = signed_receipt_key_revocation_value(&SignedReceiptKeyRevocationInput {
        key,
        reason: "compromised",
        superseded_by,
    })
    .expect("revocation value");
    let rail_revocation = record("signed-receipt-key-revocation-v1", vec![
        string(molten_preserves_shell::EVIDENCE_SIGNED_RECEIPT_KEY_REVOCATION_SCHEMA),
        record("key", vec![
            string(&key.key_ref),
            string(&key.key_id),
            string(&key.signer),
            string(&key.trust_root),
        ]),
        record("reason", vec![string("compromised")]),
        record("superseded-by", vec![optional_ref_value(superseded_by)]),
        record("checks", vec![sequence(vec![
            pass("key-ref-bound"),
            pass("key-revocation-currentness-bound"),
            pass("key-revocation-is-evidence-only"),
        ])]),
    ]);
    assert_eq!(
        molten_preserves_shell::canonical_bytes(&revocation_value).expect("kernel revocation bytes"),
        molten_preserves_shell::canonical_bytes(&rail_revocation).expect("rail revocation bytes")
    );
    let revocation = parse_signed_receipt_key_revocation(&revocation_value).expect("parse revocation");
    assert_eq!(revocation.revocation_ref, canonical_hash(&rail_revocation).expect("rail revocation ref"));
}

fn record(label: &'static str, fields: Vec<IoValue>) -> IoValue {
    molten_preserves_shell::record(label, fields)
}

fn sequence(values: Vec<IoValue>) -> IoValue {
    molten_preserves_shell::sequence(values)
}

fn string(value: impl AsRef<str>) -> IoValue {
    molten_preserves_shell::string(value)
}
