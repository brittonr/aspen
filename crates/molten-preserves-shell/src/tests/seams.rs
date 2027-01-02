#[test]
fn length_prefixed_hashers_match_endianness_and_byte_layout() {
    let mut le = blake3::Hasher::new();
    super::hash_length_prefixed_le_str(&mut le, "abc", super::FieldLabel("le field")).expect("le hash");
    let mut expected_le = blake3::Hasher::new();
    expected_le.update(&3u64.to_le_bytes());
    expected_le.update(b"abc");
    assert_eq!(le.finalize(), expected_le.finalize());

    let mut be = blake3::Hasher::new();
    super::hash_length_prefixed_be_str(&mut be, "abc", super::FieldLabel("be str")).expect("be str hash");
    super::hash_length_prefixed_be_bytes(&mut be, b"xy", "be bytes").expect("be bytes hash");
    let mut expected_be = blake3::Hasher::new();
    expected_be.update(&3u64.to_be_bytes());
    expected_be.update(b"abc");
    expected_be.update(&2u64.to_be_bytes());
    expected_be.update(b"xy");
    assert_eq!(be.finalize(), expected_be.finalize());
}

#[test]
fn vocabulary_schema_and_styled_ref_validators_preserve_messages() {
    super::validate_vocabulary("fast", &["fast", "heavy"], super::FieldLabel("cost class")).expect("valid vocab");
    assert!(
        super::validate_vocabulary("slow", &["fast", "heavy"], super::FieldLabel("cost class"))
            .expect_err("invalid vocab")
            .to_string()
            .contains("unsupported cost class slow")
    );
    super::require_allowed_value("alias", &["name", "alias", "tag"], super::FieldLabel("pointer kind"))
        .expect("allowed");
    assert!(
        super::require_allowed_value("other", &["a", "b"], super::FieldLabel("target kind"))
            .expect_err("2-item denied")
            .to_string()
            .contains("unsupported target kind other; expected a or b")
    );
    assert!(
        super::require_allowed_value("other", &["a", "b", "c"], super::FieldLabel("pointer kind"))
            .expect_err("3-item denied")
            .to_string()
            .contains("unsupported pointer kind other; expected a, b, or c")
    );

    let wrong_schema = preserves::Value::from(super::string("v2"));
    assert!(
        super::require_schema_mismatch(&wrong_schema, "v1", super::FieldLabel("manifest"))
            .expect_err("schema mismatch")
            .to_string()
            .contains("manifest schema mismatch: got v2, expected v1")
    );

    let valid_ref = super::content_ref_from_bytes(b"valid-ref");
    super::validate_content_ref_styled(
        &valid_ref,
        super::FieldLabel("target"),
        super::ContentRefErrorStyle::MustBeCanonicalBlake3,
    )
    .expect("styled valid ref");
    assert!(
        super::validate_content_ref_styled(
            "",
            super::FieldLabel("target"),
            super::ContentRefErrorStyle::MustBeCanonicalBlake3
        )
        .expect_err("empty denied")
        .to_string()
        .contains("target cannot be empty")
    );
    assert!(
        super::validate_content_ref_styled(
            "bad",
            super::FieldLabel("target"),
            super::ContentRefErrorStyle::UnsupportedField
        )
        .expect_err("unsupported denied")
        .to_string()
        .contains("unsupported target bad; expected canonical content ref:")
    );
}

#[test]
fn bounded_push_and_optional_parsers_preserve_shapes() {
    let mut bounded = Vec::new();
    super::push_bounded(&mut bounded, "one", 1_usize, "items").expect("within bound");
    assert!(
        super::push_bounded(&mut bounded, "two", 1_usize, "items")
            .expect_err("exceeds bound")
            .to_string()
            .contains("items count 2 exceeds maximum 1")
    );

    let valid_ref = super::content_ref_from_bytes(b"valid-ref");
    let none_val = preserves::Value::from(super::record("none", Vec::new()));
    let some_str = preserves::Value::from(super::optional_string_value(Some("hello")));
    let bare_str = preserves::Value::from(super::string("bare"));
    assert_eq!(super::parse_optional_string_value(&none_val, "optional string").expect("none"), None);
    assert_eq!(
        super::parse_optional_string_value(&some_str, "optional string").expect("some"),
        Some("hello".to_string())
    );
    assert_eq!(
        super::parse_optional_string_value(&bare_str, "optional string").expect("bare"),
        Some("bare".to_string())
    );

    let some_ref = preserves::Value::from(super::optional_ref_value(Some(&valid_ref)));
    let bare_ref = preserves::Value::from(super::string(&valid_ref));
    assert_eq!(
        super::parse_optional_ref_styled(&none_val, "optional ref", super::ContentRefErrorStyle::ExpectedForField)
            .expect("none ref"),
        None
    );
    assert_eq!(
        super::parse_optional_ref_styled(&some_ref, "optional ref", super::ContentRefErrorStyle::ExpectedForField)
            .expect("some ref"),
        Some(valid_ref.clone())
    );
    assert_eq!(
        super::parse_optional_ref_styled(&bare_ref, "optional ref", super::ContentRefErrorStyle::ExpectedForField)
            .expect("bare ref"),
        Some(valid_ref)
    );
}

#[test]
fn canonical_record_helpers_match_packed_and_keyed_digests() {
    let value = super::record("seam-record-v1", vec![super::string("payload")]);
    let unkeyed = super::canonical_record(value.clone()).expect("unkeyed record");
    let expected_bytes = super::canonical_bytes(&value).expect("canonical bytes");
    assert_eq!(unkeyed.bytes, expected_bytes);
    assert_eq!(unkeyed.value, value);
    assert_eq!(unkeyed.record_ref, super::content_ref_from_bytes(&expected_bytes));

    let context = "onixresearch.molten.seam-test.record.v1";
    let scope = super::KeyedRecordScope { context, kind: "plan" };
    let keyed = super::keyed_canonical_record(scope, value.clone()).expect("keyed record");
    let mut hasher = blake3::Hasher::new_derive_key(context);
    hasher.update(&(4u64).to_be_bytes());
    hasher.update(b"plan");
    hasher.update(&(expected_bytes.len() as u64).to_be_bytes());
    hasher.update(&expected_bytes);
    assert_eq!(keyed.record_ref, format!("blake3:{}", hasher.finalize().to_hex()));
    assert_eq!(keyed.bytes, expected_bytes);

    let max_bytes = u64::try_from(expected_bytes.len().saturating_sub(1)).expect("len fits u64");
    let denied =
        super::bounded_keyed_canonical_record(scope, value, Some(max_bytes)).expect_err("oversized record denied");
    assert!(denied.to_string().contains("exceeds its canonical byte bound"));
}
