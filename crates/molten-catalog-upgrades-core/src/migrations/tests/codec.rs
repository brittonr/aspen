//! Record readers: optional encodings, integers, check statuses, schemas and reference denials keep
//! the shell's accept/deny decisions and texts.
// r[verify molten.catalog.no_std_catalog_upgrades_and_policy_kernel]

use molten_preserves_core::build::*;
use molten_preserves_core::model::signed::*;
use molten_preserves_core::model::*;

use super::fixtures::*;
use crate::migrations::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

#[test]
fn optional_refs_admit_none_some_and_a_bare_string() {
    let reference = test_ref("artifact");
    let decode = |value: PackedValue| codec::record_optional_ref(&record("from", vec![value]), "from");
    assert_eq!(decode(record("none", Vec::new())).expect("none"), None);
    assert_eq!(decode(record("some", vec![string(&reference)])).expect("some"), Some(reference.clone()));
    assert_eq!(decode(string(&reference)).expect("bare"), Some(reference));
    let denied = decode(true_value()).expect_err("not a ref");
    assert_eq!(denied.to_string(), "expected string for optional ref");
}

#[test]
fn a_non_canonical_ref_is_denied_with_the_nested_reference_failure() {
    let denied = codec::validate_ref("blake3:short", molten_preserves_core::view::FieldLabel("upgrade plan ref"))
        .expect_err("short digest");
    let message = denied.to_string();
    let expected_prefix =
        "upgrade plan ref must be a canonical content ref, got blake3:short: invalid harness artifact: ";
    assert!(message.starts_with(expected_prefix), "{message}");
    assert!(message.ends_with(", got blake3:short"), "{message}");
    let empty =
        codec::validate_ref("", molten_preserves_core::view::FieldLabel("upgrade plan ref")).expect_err("empty");
    assert_eq!(empty.to_string(), "upgrade plan ref cannot be empty");
    assert_eq!(
        codec::validate_ref(&test_ref("plan"), molten_preserves_core::view::FieldLabel("upgrade plan ref")),
        Ok(())
    );
}

#[test]
fn compatibility_expiry_reads_u64_and_denies_other_integers() {
    let expiry = |value: PackedValue| codec::record_optional_u64(&record("expires-at", vec![value]), "expires-at");
    assert_eq!(expiry(record("some", vec![PackedValue::from(64_u64)])).expect("in range"), Some(64));
    let too_large = PackedValue::SignedInteger(PackedInteger::from(u128::from(u64::MAX) + 1));
    let denied = expiry(too_large).expect_err("past u64");
    assert_eq!(
        denied.to_string(),
        "u64 out of range for optional u64: The value 18446744073709551616 is out of range"
    );
    let negative = PackedValue::SignedInteger(PackedInteger::from(-1_i128));
    let denied = expiry(negative).expect_err("negative");
    assert_eq!(denied.to_string(), "u64 out of range for optional u64: The value -1 is out of range");
    assert_eq!(expiry(string("soon")).expect_err("string").to_string(), "expected u64 for optional u64");
}

#[test]
fn wide_integers_render_in_decimal() {
    let mut bytes = vec![0x01];
    bytes.extend([0_u8; 16]);
    let wide = PackedInteger::from_be_bytes(&bytes).expect("minimal");
    assert_eq!(codec::numerals::decimal(&wide), "340282366920938463463374607431768211456");
    let mut negative = vec![0xfe];
    negative.extend([0xff_u8; 15]);
    negative.push(0xff);
    let wide_negative = PackedInteger::from_be_bytes(&negative).expect("minimal");
    assert_eq!(codec::numerals::decimal(&wide_negative), "-340282366920938463463374607431768211457");
}

#[test]
fn check_sets_admit_pass_and_fail_only() {
    let checks = |status: &str| {
        let check = record("check", vec![string("plan-shape"), string(status)]);
        codec::parse_checks(&record("checks", vec![molten_preserves_core::build::sequence(vec![check])]))
    };
    assert_eq!(checks("fail").expect("fail admitted"), ["plan-shape"]);
    assert_eq!(checks("deny").expect_err("deny status").to_string(), "upgrade check plan-shape has status deny");
    let names = ["plan-shape".to_string()];
    let missing = codec::require_check(&names, "no-ucm-clone", molten_preserves_core::view::FieldLabel("upgrade plan"))
        .expect_err("missing");
    assert_eq!(missing.to_string(), "upgrade plan missing no-ucm-clone check");
}

#[test]
fn receipts_deny_foreign_schemas_and_empty_check_sets() {
    let receipt = |schema: &str, checks: Vec<PackedValue>| {
        record("upgrade-receipt-v1", vec![
            string(schema),
            record("operation", vec![string("cleanup")]),
            record("decision", vec![string("pass")]),
            record("session", vec![string("cleanup"), string(test_ref("artifact"))]),
            record("task", vec![record("none", Vec::new())]),
            record("refs", vec![molten_preserves_core::build::sequence(Vec::new())]),
            record("diagnostics", vec![molten_preserves_core::build::sequence(Vec::new())]),
            record("checks", vec![molten_preserves_core::build::sequence(checks)]),
        ])
    };
    let schema = molten_preserves_core::schema::UPGRADE_RECEIPT_SCHEMA;
    let foreign =
        crate::migrations::parse_upgrade_receipt(&receipt("molten.other.v1", Vec::new())).expect_err("schema");
    assert_eq!(
        foreign.to_string(),
        format!("unsupported upgrade receipt schema molten.other.v1; expected {schema}")
    );
    let empty = crate::migrations::parse_upgrade_receipt(&receipt(schema, Vec::new())).expect_err("no checks");
    assert_eq!(empty.to_string(), "upgrade receipt missing checks");
    let check = record("check", vec![string("cleanup-safety"), string("pass")]);
    let parsed = crate::migrations::parse_upgrade_receipt(&receipt(schema, vec![check])).expect("receipt");
    assert_eq!((parsed.operation.as_str(), parsed.task_id), ("cleanup", None));
    let shape = crate::migrations::parse_upgrade_receipt(&string("receipt")).expect_err("not a record");
    assert_eq!(shape.to_string(), "expected <upgrade-receipt-v1 ...>");
}
