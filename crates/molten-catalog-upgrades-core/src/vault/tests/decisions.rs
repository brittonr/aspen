//! The decision cores: exact reveal/decrypt binding, gate-preserving redaction, bound cleanup, and
//! plaintext-required replay, each with admitted and denied cases.

use super::rehearsal::*;
use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

struct ReencryptRefs {
    ciphertext_ref: String,
    commitment_ref: String,
}

/// `encrypted` with its ciphertext and commitment refs replaced, re-encoded and parsed.
fn reencrypted_ref(encrypted: &EncryptedRef, refs: ReencryptRefs) -> EncryptedRef {
    let value = encrypted_ref_value(&EncryptedRefInput {
        ciphertext_ref: refs.ciphertext_ref,
        commitment_ref: refs.commitment_ref,
        encryption_ref: encrypted.encryption_ref.clone(),
        schema_ref: encrypted.schema_ref.clone(),
        policy_refs: encrypted.policy_refs.clone(),
        evidence_refs: encrypted.evidence_refs.clone(),
    })
    .expect("re-encrypted value");
    parse_encrypted_ref(&value).expect("re-encrypted ref")
}

fn binding<'a>(
    run: &'a SecretsFixtureRun,
    encrypted: &'a EncryptedRef,
    reveal: &'a RevealReceipt,
) -> SecretStateDecision {
    evaluate_secret_access_binding(SecretAccessBindingInput {
        secret: &run.secret,
        encrypted,
        reveal: Some(reveal),
        decrypt: Some(&run.decrypt_pass),
        expected_plaintext_ref: run.reveal_pass.plaintext_ref.as_deref(),
    })
    .expect("binding")
}

// r[verify molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
#[test]
fn exact_reveal_decrypt_binding_denies_mismatches() {
    let run = fixture_run();
    let exact = binding(&run, &run.encrypted, &run.reveal_pass);
    assert_eq!((exact.decision.as_str(), exact.plaintext_authorized), ("pass", true));
    let commitment = run.encrypted.commitment_ref.clone();
    let wrong_encrypted = reencrypted_ref(&run.encrypted, ReencryptRefs {
        ciphertext_ref: r("wrong-ciphertext"),
        commitment_ref: commitment,
    });
    let denied = binding(&run, &wrong_encrypted, &run.reveal_pass);
    assert_eq!((denied.decision.as_str(), denied.plaintext_authorized), ("deny", false));
    assert!(denied.diagnostics.iter().any(|diagnostic| diagnostic == SECRET_ACCESS_DECRYPT_ENCRYPTED_MISMATCH));
    let wrong_commitment = reencrypted_ref(&run.encrypted, ReencryptRefs {
        ciphertext_ref: r("commitment-ciphertext"),
        commitment_ref: r("wrong-commitment"),
    });
    let denied = binding(&run, &wrong_commitment, &run.reveal_pass);
    assert!(denied.diagnostics.iter().any(|diagnostic| diagnostic == SECRET_ACCESS_DECRYPT_COMMITMENT_MISMATCH));
    let stale = binding(&run, &run.encrypted, &run.reveal_denied);
    assert_eq!(stale.decision, "deny");
    assert!(stale.diagnostics.iter().any(|diagnostic| diagnostic == SECRET_ACCESS_REVEAL_FAILED));
    let missing = evaluate_secret_access_binding(SecretAccessBindingInput {
        secret: &run.secret,
        encrypted: &run.encrypted,
        reveal: None,
        decrypt: None,
        expected_plaintext_ref: None,
    })
    .expect("missing reveal");
    assert_eq!(missing.diagnostics, [SECRET_ACCESS_REVEAL_MISSING]);
}

// r[verify molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
#[test]
fn redaction_gate_rejects_diagnostic_profiles() {
    let run = fixture_run();
    let gate = evaluate_secret_redaction_gate(SecretRedactionGateInput {
        transform: &run.transform,
        private_bundle: Some(&run.private_bundle),
        required_source_ref: &run.transform.source_ref,
        required_output_ref: &run.transform.output_ref,
        requires_gate_preserving: true,
    })
    .expect("gate preserving redaction");
    assert_eq!((gate.decision.as_str(), gate.gate_preserving), ("pass", true));
    let diagnostic_value = redaction_transform_receipt_value(&RedactionTransformInput {
        source_ref: run.transform.source_ref.clone(),
        output_ref: run.transform.output_ref.clone(),
        policy_refs: vec![r("diagnostic-policy")],
        profile_ref: r("diagnostic-redaction-profile"),
        marker_refs: run.transform.marker_refs.clone(),
        is_gate_preserving: false,
        diagnostics: Vec::new(),
    })
    .expect("diagnostic transform");
    let diagnostic = parse_redaction_transform_receipt(&diagnostic_value).expect("parse diagnostic transform");
    let denied = evaluate_secret_redaction_gate(SecretRedactionGateInput {
        transform: &diagnostic,
        private_bundle: None,
        required_source_ref: &run.transform.source_ref,
        required_output_ref: &run.transform.output_ref,
        requires_gate_preserving: true,
    })
    .expect("diagnostic redaction gate");
    assert_eq!((denied.decision.as_str(), denied.gate_preserving), ("deny", false));
    assert_eq!(denied.diagnostics, [SECRET_REDACTION_PROFILE_DIAGNOSTIC_ONLY]);
}

// r[verify molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
#[test]
fn cleanup_admission_requires_bound_retention_evidence() {
    let fixture = secrets_fixture().expect("fixture");
    let (receipt, tombstone) = retention(&fixture);
    let admitted_input = SecretCleanupInput {
        secret_ref: fixture.secret.secret_ref.clone(),
        revocation_ref: r("secret-revocation"),
        tombstone_ref: tombstone.tombstone_ref.clone(),
        retention_refs: vec![receipt.receipt_ref.clone()],
        retention_receipts: vec![receipt.value.clone()],
        retention_tombstones: vec![tombstone.value.clone()],
        authority_refs: vec![r("secret-authority")],
        policy_refs: fixture.policy_refs.clone(),
    };
    let admitted = evaluate_secret_cleanup_admission(&admitted_input).expect("cleanup admission");
    assert_eq!((admitted.decision.as_str(), admitted.cleanup_authorized), ("pass", true));
    let wrong_tombstone = SecretCleanupInput {
        tombstone_ref: r("other-tombstone"),
        ..admitted_input.clone()
    };
    let mismatch = evaluate_secret_cleanup_admission(&wrong_tombstone).expect("tombstone mismatch");
    assert_eq!(mismatch.diagnostics, ["secret cleanup retention tombstone mismatch"]);
    let denied_input = SecretCleanupInput {
        retention_refs: Vec::new(),
        retention_receipts: Vec::new(),
        retention_tombstones: Vec::new(),
        ..admitted_input
    };
    let denied = evaluate_secret_cleanup_admission(&denied_input).expect("cleanup denial");
    assert_eq!((denied.decision.as_str(), denied.cleanup_authorized), ("deny", false));
    assert!(denied.diagnostics.iter().any(|diagnostic| diagnostic.contains("retention receipt")));
}

// r[verify molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
#[test]
fn plaintext_required_replay_without_reveal_is_denied() {
    let run = fixture_run();
    let replay = |reveal_receipt_ref: Option<String>| {
        let value = commitment_replay_receipt_value(&CommitmentReplayInput {
            expected_commitment_ref: run.secret.commitment_ref.clone(),
            actual_commitment_ref: run.encrypted.commitment_ref.clone(),
            reveal_receipt_ref,
            is_plaintext_required: true,
        })
        .expect("plaintext required replay");
        parse_commitment_replay_receipt(&value).expect("parse replay")
    };
    let denied = replay(None);
    assert_eq!(denied.decision, "deny");
    assert!(denied.diagnostics.join(";").contains("plaintext-required"));
    assert_eq!(replay(Some(run.reveal_pass.receipt_ref.clone())).decision, "pass");
}

// r[verify molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
#[hegel::test(test_cases = 16)]
fn reveal_authority_is_monotone(tc: hegel::TestCase) {
    let salt = tc.draw(hegel::generators::integers::<u64>().min_value(1).max_value(1_000_000));
    let reveal = |authority_refs: Vec<String>| {
        let value = reveal_receipt_value(&RevealReceiptInput {
            secret_ref: r(&format!("secret-{salt}")),
            encrypted_ref: None,
            requester_ref: r("requester"),
            purpose: "debug".to_string(),
            plaintext_ref: Some(r("plain")),
            commitment_ref: r(&format!("commitment-{salt}")),
            authority_refs,
            policy_refs: vec![r("policy")],
            resource_refs: vec![r("resource")],
            effect_handle_refs: vec![r("effect")],
            revocation_refs: Vec::new(),
        })
        .expect("reveal value");
        parse_reveal_receipt(&value).expect("reveal")
    };
    let denied = reveal(Vec::new());
    let admitted = reveal(vec![r("authority")]);
    assert_eq!((denied.decision.as_str(), denied.plaintext_ref), ("deny", None));
    assert_eq!((admitted.decision.as_str(), admitted.plaintext_ref), ("pass", Some(r("plain"))));
}
