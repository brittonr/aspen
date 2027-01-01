//! Canonical identities and summaries of every secret record kind, pinned to the pre-extraction
//! root crate.

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

const LABEL: &str = "blake3:154cdd18eb31eb81d8dc50dbbb5ee81247073ced9fad856c1277dca3c5808097";
const SECRET_NONE: &str = "blake3:19357c11553251b75e7f1aff8d28a3bd5920e31e7581687c491a0a0fd0f4b18d";
const SECRET_EXPIRY: &str = "blake3:3a18130334fa068fe362488c88459bf7434d72112e801a48281e65ddc86a9ed0";
const ENCRYPTED: &str = "blake3:7dd337855a79101a26d814fd3372ca71b22322d13ec109672282e576fa788224";
const MARKER: &str = "blake3:7d56da1b0397f009b6f47590fa9e9e980e1eaa6f8755a7fb013780a4f0674619";
const TRANSFORM_GATE: &str = "blake3:bb134b6df00310e34b01120a4f1133092a80269eb52c5ecd5eb3059dbcdfce9e";
const TRANSFORM_DIAG: &str = "blake3:961d5d02f98cd13b862df920fa7b14a654e16d05de602f96cdefea755e097705";
const TRANSFORM_DENY: &str = "blake3:308672d1aa5f607d1eb2c650523d7d7defc70d97bdaa3fb24e248b3848ac322e";
const REVEAL_PASS: &str = "blake3:60fac109ffb15c77408c824d8a9f17dbc65b471fc648c1700cfe91b5fd5e4217";
const REVEAL_BARE: &str = "blake3:24dcf09a8d483600b938e2fc0d2d64e07f06e920b5ea9bb943230f3d95abe66d";
const REVEAL_DENY: &str = "blake3:9a5cead7390a4b1a56095b40ae8967fd50d773db42dc28c3ec5311d58db50c90";
const REVEAL_REVOKED: &str = "blake3:db9c66d092fa50d746fd11e3e610dc3fb18e2ce9b8249c424b4959ceab238997";
const DECRYPT_PASS: &str = "blake3:ba44495c87469d49f3235f9eaaa0c17e9e9a963f955b5d3618c1ca7c53d57d31";
const DECRYPT_DENY: &str = "blake3:77b183daf51733d90e668a36346517192b4872c57716b2c7c2960680813ee7b1";
const DECRYPT_MISMATCH: &str = "blake3:b1cd0af1de954a2b36b0818063a258b2989e881beff1b67ca9ae9bdb3c68a95d";
const REPLAY_PASS: &str = "blake3:c1c516217296d05b2d8ea4fcad20df1ca9d55233c59384d5b45d2fd36e75284f";
const REPLAY_PLAIN: &str = "blake3:6cc544367923e39ed4a764182d96962c27102ce51c61db4f830e7ac45b69cb85";
const REPLAY_MISMATCH: &str = "blake3:7b5818642ca106cf6c27252b51e3ac6e346925012b30b4f0c4530d764495b5bb";
const BUNDLE_GATE: &str = "blake3:e443604ccd48a20319eaf46adef0e1eb35d44a2130aef2fba65fa97d4dee4344";
const BUNDLE_DIAG: &str = "blake3:38a5ca547ddb7ffae526814e10a8326ca16d705b73f235113e77c18091c2e23d";
const CLEANUP_DENY: &str = "blake3:9eb07133b5214e072530fb9cd578a8303dd1725053cac6b5a8dfdb78ad407f87";

fn summary(kind: &str, value: &PackedValue) -> String {
    secrets_summary(kind, value).expect("summary")
}

// r[verify molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
#[test]
fn reference_records_keep_their_identities_and_summaries() {
    let label = confidential_label_value(&label_input()).expect("label");
    assert_eq!(hash(&label), LABEL);
    let expected =
        format!("confidential-label surface=trace field=/events/*/payload classification=credential ref={LABEL}");
    assert_eq!(summary("confidential-label", &label), expected);
    let (scope, commitment) = (r("scope"), r("commitment"));
    for (expiry, expected_ref) in [(None, SECRET_NONE), (Some(r("expiry")), SECRET_EXPIRY)] {
        let secret = secret_ref_value(&secret_input(expiry)).expect("secret");
        assert_eq!(hash(&secret), expected_ref);
        let expected = format!(
            "secret id=secret:parity scope={scope} commitment={commitment} ref={expected_ref} plaintext=redacted"
        );
        assert_eq!(summary("secret-ref", &secret), expected);
    }
    let encrypted = encrypted_ref_value(&encrypted_input()).expect("encrypted");
    assert_eq!(hash(&encrypted), ENCRYPTED);
    let ciphertext = r("ciphertext");
    let expected =
        format!("encrypted-ref ciphertext={ciphertext} commitment={commitment} ref={ENCRYPTED} authority=required");
    assert_eq!(summary("encrypted-ref", &encrypted), expected);
    let marker = redaction_marker_value(&marker_input()).expect("marker");
    assert_eq!(hash(&marker), MARKER);
    let expected = format!("redaction-marker reason=private commitment={commitment} ref={MARKER}");
    assert_eq!(summary("redaction-marker", &marker), expected);
}

// r[verify molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
#[test]
fn transform_receipts_keep_their_identities_and_check_paths() {
    let (source, output) = (r("source"), r("output"));
    for (is_gate_preserving, expected_ref) in [(true, TRANSFORM_GATE), (false, TRANSFORM_DIAG)] {
        let value = redaction_transform_receipt_value(&transform_input(is_gate_preserving, Vec::new())).expect("value");
        assert_eq!(hash(&value), expected_ref);
        let expected = format!("redaction-transform decision=pass source={source} output={output} ref={expected_ref}");
        assert_eq!(summary("redaction-transform-receipt", &value), expected);
    }
    let denied = redaction_transform_receipt_value(&transform_input(true, vec!["denied".to_string()])).expect("deny");
    assert_eq!(hash(&denied), TRANSFORM_DENY);
    let error = secrets_summary("redaction-transform-receipt", &denied).expect_err("gate check absent on deny");
    assert_eq!(error.to_string(), "missing secrets check semantic-evidence-preserved");
}

// r[verify molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
#[test]
fn reveal_and_decrypt_receipts_keep_their_identities() {
    let secret = r("secret");
    let encrypted = r("encrypted");
    let reveals = [
        (
            reveal_input(Some(encrypted.clone()), RevealAuthorityState::Authorized),
            REVEAL_PASS,
            "pass",
            encrypted.as_str(),
        ),
        (reveal_input(None, RevealAuthorityState::Authorized), REVEAL_BARE, "pass", "none"),
        (
            reveal_input(Some(encrypted.clone()), RevealAuthorityState::Unauthorized),
            REVEAL_DENY,
            "deny",
            encrypted.as_str(),
        ),
        (reveal_input(None, RevealAuthorityState::Revoked), REVEAL_REVOKED, "deny", "none"),
    ];
    for (input, expected_ref, decision, bound) in reveals {
        let value = reveal_receipt_value(&input).expect("reveal");
        assert_eq!(hash(&value), expected_ref);
        let expected = format!(
            "reveal-receipt decision={decision} purpose=replay secret={secret} encrypted={bound} ref={expected_ref}"
        );
        assert_eq!(summary("reveal-receipt", &value), expected);
    }
    let decrypts = [
        (decrypt_input(Some(r("reveal")), "commitment"), DECRYPT_PASS, "pass"),
        (decrypt_input(None, "commitment"), DECRYPT_DENY, "deny"),
        (decrypt_input(Some(r("reveal")), "other"), DECRYPT_MISMATCH, "deny"),
    ];
    for (input, expected_ref, decision) in decrypts {
        let value = decrypt_receipt_value(&input).expect("decrypt");
        assert_eq!(hash(&value), expected_ref);
        let expected =
            format!("decrypt-receipt decision={decision} purpose=adapter-use encrypted={encrypted} ref={expected_ref}");
        assert_eq!(summary("decrypt-receipt", &value), expected);
    }
}

// r[verify molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
#[test]
fn lifecycle_receipts_keep_their_identities() {
    let commitment = r("commitment");
    let replays = [
        (replay_input("commitment", false), REPLAY_PASS, "pass", commitment.clone()),
        (replay_input("commitment", true), REPLAY_PLAIN, "deny", commitment.clone()),
        (replay_input("other", false), REPLAY_MISMATCH, "deny", r("other")),
    ];
    for (input, expected_ref, decision, actual) in replays {
        let value = commitment_replay_receipt_value(&input).expect("replay");
        assert_eq!(hash(&value), expected_ref);
        let expected =
            format!("commitment-replay decision={decision} expected={commitment} actual={actual} ref={expected_ref}");
        assert_eq!(summary("commitment-replay-receipt", &value), expected);
    }
    for (is_gate_preserving, expected_ref) in [(true, BUNDLE_GATE), (false, BUNDLE_DIAG)] {
        let value = private_bundle_profile_value(&bundle_input(is_gate_preserving)).expect("bundle");
        assert_eq!(hash(&value), expected_ref);
        let profile = r("bundle-profile");
        let expected =
            format!("private-bundle-profile profile={profile} encrypted=2 gate-preserving={is_gate_preserving}");
        assert_eq!(summary("private-bundle-profile", &value), expected);
    }
}

// r[verify molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
#[test]
fn cleanup_without_valid_retention_evidence_is_a_receipted_denial() {
    let input = SecretCleanupInput {
        secret_ref: r("secret"),
        revocation_ref: r("revocation"),
        tombstone_ref: r("tombstone"),
        retention_refs: vec![r("retention")],
        retention_receipts: vec![molten_preserves_core::build::string("not-a-receipt")],
        retention_tombstones: vec![molten_preserves_core::build::string("not-a-tombstone")],
        authority_refs: Vec::new(),
        policy_refs: Vec::new(),
    };
    let value = secret_cleanup_receipt_value(&input).expect("cleanup");
    assert_eq!(hash(&value), CLEANUP_DENY);
    let (secret, tombstone) = (r("secret"), r("tombstone"));
    let expected = format!("secret-cleanup decision=deny secret={secret} tombstone={tombstone} ref={CLEANUP_DENY}");
    assert_eq!(summary("secret-cleanup-receipt", &value), expected);
    let decision = evaluate_secret_cleanup_admission(&input).expect("admission");
    let expected = [
        "secret cleanup retention tombstone invalid",
        "secret cleanup retention receipt invalid",
        "secret cleanup retention receipt refs mismatch",
        "secret cleanup requires passing private-secret retention receipt",
        "secret cleanup requires authority evidence",
        "secret cleanup requires policy evidence",
    ];
    assert_eq!((decision.decision.as_str(), decision.cleanup_authorized), ("deny", false));
    assert_eq!(decision.diagnostics, expected);
}

// r[verify molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
#[test]
fn parsed_records_carry_the_identity_of_their_value() {
    let secret = secret_ref_value(&secret_input(None)).expect("secret");
    let parsed = parse_secret_ref(&secret).expect("parse");
    assert_eq!((parsed.secret_ref.as_str(), &parsed.value), (SECRET_NONE, &secret));
    let label = parse_confidential_label(&confidential_label_value(&label_input()).expect("label")).expect("parse");
    assert_eq!(label.label_ref, LABEL);
    let bundle = parse_private_bundle_profile(&private_bundle_profile_value(&bundle_input(true)).expect("bundle"))
        .expect("parse bundle");
    assert_eq!((bundle.profile_ref, bundle.is_gate_preserving), (r("bundle-profile"), true));
}
