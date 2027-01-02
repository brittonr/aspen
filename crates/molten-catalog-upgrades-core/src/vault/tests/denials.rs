//! Denial messages and classes, pinned to the pre-extraction root crate's `Failure` messages.

use molten_preserves_core::build::*;
use molten_preserves_core::fault::*;

use super::*;
use crate::failure::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

fn denial<T: core::fmt::Debug>(result: crate::failure::Result<T>) -> String {
    let error = result.expect_err("denied");
    assert_eq!(error.failure_kind(), FailureKind::InvalidHarness);
    error.to_string()
}

/// `value` with field `index` replaced by `field`.
fn with_field(value: &PackedValue, index: usize, field: PackedValue) -> PackedValue {
    let PackedValue::Record(packed) = value else {
        panic!("record")
    };
    let mut fields = packed.fields.clone();
    fields[index] = field;
    PackedValue::record((*packed.label).clone(), fields)
}

fn checks(entries: &[(&str, &str)]) -> PackedValue {
    molten_preserves_core::build::checks_value(entries)
}

// r[verify molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
#[test]
fn builders_deny_with_the_shell_messages() {
    let mut bad_ref = secret_input(None);
    bad_ref.scope_ref = "blake3:nothex".to_string();
    let expected = "secret scope ref must be a canonical content ref: invalid harness artifact: content ref must be \
                    blake3:<64 lowercase hex chars>, got blake3:nothex";
    assert_eq!(denial(secret_ref_value(&bad_ref)), expected);
    let mut bad_use = secret_input(None);
    bad_use.allowed_uses = vec!["steal".to_string()];
    assert_eq!(denial(secret_ref_value(&bad_use)), "unsupported secret purpose steal");
    let mut many = secret_input(None);
    many.evidence_refs = (0..33).map(|index| r(&format!("evidence-{index}"))).collect();
    assert_eq!(denial(secret_ref_value(&many)), "secret evidence ref count 33 exceeds maximum 32");
    let mut empty = label_input();
    empty.surface = String::new();
    assert_eq!(denial(confidential_label_value(&empty)), "confidential label surface must not be empty");
    let mut class = label_input();
    class.classification = "public".to_string();
    assert_eq!(denial(confidential_label_value(&class)), "unsupported confidential classification public");
    let mut reason = marker_input();
    reason.reason = "other".to_string();
    assert_eq!(denial(redaction_marker_value(&reason)), "unsupported redaction reason other");
    assert!(secret_ref_value(&secret_input(None)).is_ok(), "the unaltered input is admitted");
}

// r[verify molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
#[test]
fn parsers_deny_malformed_shapes_with_the_shell_messages() {
    let bare_secret = record("secret-ref-v1", Vec::new());
    assert_eq!(denial(parse_secret_ref(&bare_secret)), "expected <secret-ref-v1 ...> with arity 11");
    let short_reveal = record("reveal-receipt-v1", vec![molten_preserves_core::build::u64_value(1)]);
    assert_eq!(denial(parse_reveal_receipt(&short_reveal)), "expected <reveal-receipt-v1 ...> with arity 9");
    let encrypted = encrypted_ref_value(&encrypted_input()).expect("encrypted");
    let schema = with_field(&encrypted, 0, string("x"));
    let expected = "unsupported encrypted ref schema x; expected molten.secrets.encrypted-ref.v1";
    assert_eq!(denial(parse_encrypted_ref(&schema)), expected);
    let ciphertext = record("ciphertext", vec![molten_preserves_core::build::u64_value(1), string(r("c"))]);
    let arity = with_field(&encrypted, 1, ciphertext);
    assert_eq!(denial(parse_encrypted_ref(&arity)), "expected <ciphertext ...> with arity 1");
    let maybe = checks(&[
        ("ciphertext-not-authority", "pass"),
        ("commitment-bound", "maybe"),
        ("schema-bound", "pass"),
    ]);
    let status = with_field(&encrypted, 7, maybe);
    assert_eq!(denial(parse_encrypted_ref(&status)), "unsupported check status maybe");
    let other = checks(&[
        ("ciphertext-not-authority", "pass"),
        ("other-check", "pass"),
        ("schema-bound", "fail"),
    ]);
    let missing = with_field(&encrypted, 7, other);
    assert_eq!(denial(parse_encrypted_ref(&missing)), "missing secrets check commitment-bound");
    assert_eq!(parse_encrypted_ref(&encrypted).expect("admitted").value, encrypted);
}

// r[verify molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
#[test]
fn parsers_deny_malformed_fields_with_the_shell_messages() {
    let reveal =
        reveal_receipt_value(&reveal_input(Some(r("encrypted")), RevealAuthorityState::Authorized)).expect("reveal");
    let bare = with_field(&reveal, 6, record("plaintext-ref", vec![string("bare")]));
    let expected = "reveal plaintext ref must be <none> or <some \"blake3:...\">";
    assert_eq!(denial(parse_reveal_receipt(&bare)), expected);
    let short = record("some", vec![string("blake3:abc")]);
    let bad_some = with_field(&reveal, 6, record("plaintext-ref", vec![short]));
    let expected = "reveal plaintext ref must be a canonical content ref: invalid harness artifact: content ref must be \
                    blake3:<64 lowercase hex chars>, got blake3:abc";
    assert_eq!(denial(parse_reveal_receipt(&bad_some)), expected);
    let decision = with_field(&reveal, 1, record("decision", vec![string("maybe")]));
    assert_eq!(denial(parse_reveal_receipt(&decision)), "unsupported secrets decision maybe");
    let bundle = private_bundle_profile_value(&bundle_input(true)).expect("bundle");
    let flag = with_field(&bundle, 5, record("gate-preserving", vec![molten_preserves_core::build::u64_value(1)]));
    assert_eq!(denial(parse_private_bundle_profile(&flag)), "expected bool for private bundle gate preserving");
    let unknown = record("unknown-kind", vec![molten_preserves_core::build::u64_value(1)]);
    assert_eq!(denial(secrets_summary("unknown-kind", &unknown)), "not a secrets artifact");
    assert_eq!(parse_reveal_receipt(&reveal).expect("admitted").decision, "pass");
}

// r[verify molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
#[test]
fn optional_refs_reject_bare_strings_as_some() {
    // r[verify molten.runtime_spine.canonical_preserves_identity_and_embedded_scan]
    let reference = r("optional");
    let some = molten_preserves_core::build::optional_ref_value(Some(&reference));
    let wrapped = record("plaintext-ref", vec![some]);
    let read = super::super::grammar::read_optional_ref(
        &wrapped,
        "plaintext-ref",
        molten_preserves_core::view::FieldLabel("plaintext ref"),
    );
    assert_eq!(read.expect("wrapped"), Some(reference.clone()));
    let none = record("plaintext-ref", vec![molten_preserves_core::build::optional_ref_value(None)]);
    assert_eq!(
        super::super::grammar::read_optional_ref(
            &none,
            "plaintext-ref",
            molten_preserves_core::view::FieldLabel("plaintext ref")
        )
        .expect("none"),
        None
    );
    let bare = record("plaintext-ref", vec![string(&reference)]);
    let error = super::super::grammar::read_optional_ref(
        &bare,
        "plaintext-ref",
        molten_preserves_core::view::FieldLabel("plaintext ref"),
    )
    .expect_err("bare");
    assert!(matches!(error, KernelError::View(_)), "a bare string is not a canonical Some");
}
