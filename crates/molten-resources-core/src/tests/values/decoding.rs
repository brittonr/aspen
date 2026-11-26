//! Record reader refusals: shape, schema, checks, validity, and integer range.

use super::*;

/// The grant record with field `index` replaced by `replacement`.
fn grant_with_field(index: usize, replacement: PackedValue) -> PackedValue {
    let grant_value = sample_grant(KIND_TRACE_BYTES, 4, None).expect("grant");
    let PackedValue::Record(mut record) = grant_value else {
        panic!("a grant is a record");
    };
    record.fields[index] = replacement;
    PackedValue::Record(record)
}

fn refusal(value: &PackedValue) -> String {
    parse_resource_grant(value).expect_err("malformed grant").to_string()
}

#[test]
fn wrong_record_and_schema_are_refused() {
    let consumption = molten_preserves_core::build::record("resource-grant-v2", Vec::new());
    assert_eq!(refusal(&consumption), "expected <resource-grant-v1 ...>");
    let other_schema = grant_with_field(0, molten_preserves_core::build::string("other.schema"));
    assert_eq!(refusal(&other_schema), "expected resource grant schema molten.resources.grant.v1, got other.schema");
}

#[test]
fn missing_validity_and_authority_check_are_refused() {
    let validity = grant_with_field(7, molten_preserves_core::build::record("validity", Vec::new()));
    assert_eq!(refusal(&validity), "resource grant missing validity");
    let checks = grant_with_field(12, molten_preserves_core::build::checks_value(&[("bounded-resource", "pass")]));
    assert_eq!(refusal(&checks), "resource evidence missing passing resource-grant-not-data-authority check");
}

#[test]
fn integers_outside_u64_are_refused_with_their_decimal_text() {
    let negative = molten_preserves_core::build::record("amount", vec![PackedValue::from(-5_i64)]);
    assert_eq!(refusal(&grant_with_field(4, negative)), "u64 out of range for amount: The value -5 is out of range");
    let beyond = PackedValue::from(u128::from(u64::MAX) + 1);
    let huge = molten_preserves_core::build::record("amount", vec![beyond]);
    assert_eq!(
        refusal(&grant_with_field(4, huge)),
        "u64 out of range for amount: The value 18446744073709551616 is out of range"
    );
    let text = molten_preserves_core::build::record("amount", vec![molten_preserves_core::build::string("4")]);
    assert_eq!(refusal(&grant_with_field(4, text)), "expected u64 for amount");
}

#[test]
fn integers_beyond_i128_render_exact_decimal_text() {
    let bytes = [0x01, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    let positive = molten_preserves_core::model::signed::PackedInteger::from_be_bytes(&bytes).expect("minimal");
    let amount = molten_preserves_core::build::record("amount", vec![PackedValue::SignedInteger(positive)]);
    assert_eq!(
        refusal(&grant_with_field(4, amount)),
        "u64 out of range for amount: The value 340282366920938463463374607431768211456 is out of range"
    );
    let negative_bytes = [
        0xfe, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff,
    ];
    let negative =
        molten_preserves_core::model::signed::PackedInteger::from_be_bytes(&negative_bytes).expect("minimal");
    let amount = molten_preserves_core::build::record("amount", vec![PackedValue::SignedInteger(negative)]);
    assert_eq!(
        refusal(&grant_with_field(4, amount)),
        "u64 out of range for amount: The value -340282366920938463463374607431768211457 is out of range"
    );
}

#[test]
fn optional_refs_and_ref_sequences_are_checked() {
    let parent = molten_preserves_core::build::record("parent", vec![molten_preserves_core::build::string("bare")]);
    assert_eq!(refusal(&grant_with_field(8, parent)), "expected optional ref for parent");
    let policy =
        molten_preserves_core::build::record("policy", vec![molten_preserves_core::build::refs_sequence(&["x"])]);
    assert_eq!(
        refusal(&grant_with_field(10, policy)),
        "expected canonical content ref for policy, got x: invalid harness artifact: content ref must start with \
         blake3:, got x"
    );
    let flat = molten_preserves_core::build::record("policy", vec![molten_preserves_core::build::string("x")]);
    assert_eq!(refusal(&grant_with_field(10, flat)), "expected sequence for policy");
}
