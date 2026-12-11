// r[verify molten.evidence_gates.no_std_evidence_proof_kernel]

use super::*;
use crate::denial::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

fn receipt_value() -> molten_preserves_core::model::PackedValue {
    molten_preserves_core::build::record("gate-receipt-placeholder", vec![molten_preserves_core::build::string("ok")])
}

fn sealed_receipt(signer: &str, root: &str, key: &str) -> molten_preserves_core::model::PackedValue {
    sign_receipt(&SignReceiptInput {
        receipt: &receipt_value(),
        signer,
        purpose: PASS_EVIDENCE_PURPOSE,
        trust_root: root,
        key,
        parents: &[],
    })
    .expect("sign receipt")
}

fn message<T: core::fmt::Debug>(result: Result<T, EvidenceError>) -> String {
    match result {
        Err(EvidenceError::Invalid(message)) => message,
        other => panic!("expected an invalid-artifact refusal, got {other:?}"),
    }
}

fn key(key_id: &str, material: &str) -> SignedReceiptKey {
    let value = signed_receipt_key_value(&SignedReceiptKeyInput {
        key_id,
        signer: "release-signer",
        trust_root: "release-root",
        key: material,
        generation: 1,
        predecessor_ref: None,
    })
    .expect("key value");
    parse_signed_receipt_key(&value).expect("parse key")
}

#[test]
fn verification_binds_purpose_key_signer_and_subject() {
    let signed = sealed_receipt("local", "root", "key");
    let verified = verify_signed_receipt(&signed, PASS_EVIDENCE_PURPOSE, "root", "key").expect("verify receipt");
    assert_eq!(verified.subject_ref, molten_preserves_core::build::canonical_hash(&receipt_value()));
    assert_eq!(verified.envelope_ref, molten_preserves_core::build::canonical_hash(&signed));
    assert!(message(verify_signed_receipt(&signed, "diagnostic", "root", "key")).contains("purpose"));
    assert_eq!(
        message(verify_signed_receipt(&signed, PASS_EVIDENCE_PURPOSE, "root", "wrong")),
        "signed receipt signature verification failed"
    );
    let wrong_signer = verify_signed_receipt_with_policy(&signed, &VerifySignedReceiptPolicy {
        required_purpose: PASS_EVIDENCE_PURPOSE,
        trust_root: "root",
        key: "key",
        expected_signer: Some("other-signer"),
        expected_subject_ref: None,
    });
    assert!(message(wrong_signer).starts_with("signed receipt signer local does not match"));
}

#[test]
fn tampered_subject_is_refused() {
    let signed = sealed_receipt("local", "root", "key");
    let molten_preserves_core::model::PackedValue::Record(mut envelope) = signed else {
        panic!("signed receipt is a record");
    };
    envelope.fields[1] = molten_preserves_core::build::record("subject", vec![
        molten_preserves_core::build::string(molten_preserves_core::build::canonical_hash(&receipt_value())),
        molten_preserves_core::build::record("gate-receipt-placeholder", vec![molten_preserves_core::build::string(
            "forged",
        )]),
    ]);
    let tampered = molten_preserves_core::model::PackedValue::Record(envelope);
    assert!(
        message(verify_signed_receipt(&tampered, PASS_EVIDENCE_PURPOSE, "root", "key"))
            .starts_with("signed receipt subject ref mismatch")
    );
}

fn keyring_policy<'a>(
    keys: &'a [SignedReceiptKey],
    revocations: &'a [SignedReceiptKeyRevocation],
) -> VerifySignedReceiptKeyringPolicy<'a> {
    VerifySignedReceiptKeyringPolicy {
        required_purpose: PASS_EVIDENCE_PURPOSE,
        trust_root: "release-root",
        expected_signer: Some("release-signer"),
        expected_subject_ref: None,
        required_key_ref: None,
        required_key_id: None,
        keys,
        revocations,
    }
}

#[test]
fn keyring_enforces_current_unrevoked_keys() {
    let signed = sealed_receipt("release-signer", "release-root", "release-key");
    let current = key("release-key-1", "release-key");
    let keys = vec![current.clone()];
    let verified =
        verify_signed_receipt_with_keyring_policy(&signed, &keyring_policy(&keys, &[])).expect("current key");
    assert_eq!(verified.key_ref, current.key_ref);

    let revocation_value = signed_receipt_key_revocation_value(&SignedReceiptKeyRevocationInput {
        key: &current,
        reason: "compromised",
        superseded_by: None,
    })
    .expect("revocation value");
    let revocations = vec![parse_signed_receipt_key_revocation(&revocation_value).expect("parse revocation")];
    let revoked = verify_signed_receipt_with_keyring_policy(&signed, &keyring_policy(&keys, &revocations));
    assert!(message(revoked).contains("revoked"));

    let twins = vec![current, key("release-key-2", "release-key")];
    assert_eq!(
        message(verify_signed_receipt_with_keyring_policy(&signed, &keyring_policy(&twins, &[]))),
        "signed receipt keyring matched 2 current keys; specify --key-ref or --key-id"
    );
}

#[test]
fn signature_identity_is_blake3_over_canonical_bytes_and_material() {
    let receipt = receipt_value();
    let mut material = molten_preserves_core::writer::encode_canonical(&receipt);
    material.extend_from_slice(b"s\0p\0r\0k");
    assert_eq!(
        signature_for(&receipt, "s", "p", "r", "k"),
        molten_preserves_core::identity::ContentRef::of_bytes(&material).into_string()
    );
    assert_ne!(signature_for(&receipt, "s", "p", "r", "k"), signature_for(&receipt, "s", "p", "r", "k2"));
}
