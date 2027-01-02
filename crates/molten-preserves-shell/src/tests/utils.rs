use super::*;

#[test]
fn parser_toolkit_builds_and_parses_common_ref_shapes() {
    const MAX_REFS: u64 = 4;
    let first = super::content_ref_from_bytes(b"toolkit-first-ref");
    let second = super::content_ref_from_bytes(b"toolkit-second-ref");
    let record = super::record("refs", vec![super::refs_sequence(&[first.clone(), second.clone()])]);
    let refs = super::record_content_ref_strings(
        &preserves::Value::from(record),
        super::RecordField {
            record: "refs",
            field: "toolkit refs",
        },
        MAX_REFS,
    )
    .expect("parse refs");
    assert_eq!(refs, vec![first, second]);

    let some = super::optional_ref_value(refs.first().map(String::as_str));
    assert_eq!(
        super::optional_content_ref_string(&preserves::Value::from(some), "optional ref").expect("optional ref"),
        refs.first().cloned()
    );
}

#[test]
fn parser_toolkit_rejects_malformed_shapes_and_checks() {
    // r[verify molten.preserves_rail_toolkit.parser_builders]
    // r[verify molten.preserves_rail_toolkit.check_sets]
    // r[verify molten.preserves_rail_toolkit.negative_shapes]
    const MAX_REFS: u64 = 4;
    let wrong_label = super::record("wrong", Vec::new());
    assert!(super::simple_record_fields(&wrong_label, "expected", 0).is_err());

    let wrong_arity = super::record("expected", vec![super::string("extra")]);
    assert!(super::simple_record_fields(&wrong_arity, "expected", 0).is_err());

    let wrong_type = preserves::Value::from(super::u64_value(1));
    assert!(super::required_string_field(&wrong_type, "string field").is_err());

    let invalid_ref_record = super::record("refs", vec![super::sequence(vec![super::string("blake3:not-valid")])]);
    assert!(
        super::record_content_ref_strings(
            &preserves::Value::from(invalid_ref_record),
            super::RecordField {
                record: "refs",
                field: "toolkit refs",
            },
            MAX_REFS,
        )
        .is_err()
    );

    let checks = super::checks_value(&[("shape", "pass")]);
    let parsed =
        super::parse_checks_record(&preserves::Value::from(checks), MAX_REFS, "toolkit").expect("parse checks");
    assert!(super::require_checks_present(&parsed, &["missing"], "toolkit").is_err());

    let duplicate = super::checks_value(&[("shape", "pass"), ("shape", "pass")]);
    assert!(super::parse_checks_record(&preserves::Value::from(duplicate), MAX_REFS, "toolkit").is_err());

    let unsupported = super::checks_value(&[("shape", "unknown")]);
    assert!(super::parse_checks_record(&preserves::Value::from(unsupported), MAX_REFS, "toolkit").is_err());
}

#[test]
fn content_ref_parser_rejects_non_canonical_shapes() {
    // r[verify molten.runtime_spine.canonical_content_refs.shape]
    // r[verify molten.runtime_spine.canonical_content_refs.filename_readback]
    // r[verify molten.runtime_spine.canonical_content_refs.scoped_aliases]
    // r[verify molten.runtime_spine.canonical_content_refs.negative_tests]
    let valid = "blake3:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
    super::validate_content_ref(valid).expect("valid ref");
    let parsed = super::ContentRef::parse(valid).expect("parsed ref");
    assert_eq!(parsed.as_str(), valid);
    assert_eq!(parsed.into_string(), valid);
    assert_eq!(
        super::content_ref_from_hex("0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef")
            .expect("ref from hex"),
        valid
    );

    for invalid in [
        "",
        "blake3:",
        "blake3:fixture",
        "blake3:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcde",
        "blake3:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef0",
        "blake3:0123456789ABCDEF0123456789abcdef0123456789abcdef0123456789abcdef",
        "sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",
        "b3:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",
        "blake3:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdeg",
        "blake3:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcde/",
    ] {
        assert!(super::validate_content_ref(invalid).is_err(), "invalid ref accepted: {invalid}");
    }

    for invalid_hex in [
        "",
        "fixture",
        "0123456789ABCDEF0123456789abcdef0123456789abcdef0123456789abcdef",
        "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcde/",
        "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef0",
    ] {
        assert!(super::content_ref_from_hex(invalid_hex).is_err(), "invalid filename digest accepted: {invalid_hex}");
    }
}

#[test]
fn typed_domain_newtypes_parse_format_and_reject_invalid_values() {
    let stable = super::StableId::parse("node:alpha-1").expect("stable id");
    assert_eq!(stable.as_str(), "node:alpha-1");
    assert_eq!(stable.clone().into_string(), "node:alpha-1");
    assert_eq!(super::SchemaId::parse("molten.schema.v1").expect("schema id").as_str(), "molten.schema.v1");
    assert_eq!(super::OperationId::parse("storage.read").expect("operation id").as_str(), "storage.read");
    assert_eq!(super::ProfileId::parse("production").expect("profile id").as_str(), "production");
    assert_eq!(super::Decision::parse("pass").expect("decision").as_str(), "pass");
    assert_eq!(super::CheckStatus::parse("diagnostic").expect("check status").as_str(), "diagnostic");
    assert_eq!(super::ReplayClass::parse("deterministic").expect("replay class").as_str(), "deterministic");

    assert!(super::StableId::parse("").is_err());
    assert!(super::StableId::parse("bad/id").is_err());
    assert!(super::OperationId::parse("Storage.read").is_err());
    assert!(super::Decision::parse("maybe").is_err());
    assert!(super::CheckStatus::parse("unknown").is_err());
    assert!(super::ReplayClass::parse("nondeterministic").is_err());
}

#[test]
fn content_ref_serde_keeps_wire_string_and_rejects_invalid_input() {
    let valid = "blake3:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
    let parsed = super::ContentRef::parse(valid).expect("valid content ref");
    let rendered = serde_json::to_string(&parsed).expect("serialized ref");
    assert_eq!(rendered, format!("\"{valid}\""));
    let decoded: super::ContentRef = serde_json::from_str(&rendered).expect("decoded ref");
    assert_eq!(decoded, parsed);
    assert_eq!(decoded.to_string(), valid);
    assert!(serde_json::from_str::<super::ContentRef>("\"blake3:not-hex\"").is_err());
    assert!(serde_json::from_str::<super::ContentRef>("\"/tmp/not-a-ref\"").is_err());
}

#[test]
fn canonical_content_ref_matches_canonical_hash() {
    let value = super::parse_text("<content-ref-fixture [#t 42]>").expect("parse fixture");
    let reference = super::canonical_content_ref(&value).expect("canonical content ref");
    assert_eq!(reference.as_str(), super::canonical_hash(&value).expect("canonical hash"));
}

#[test]
fn optional_content_refs_have_one_canonical_encoding() {
    // r[verify molten.runtime_spine.canonical_preserves_identity_and_embedded_scan]
    let reference = super::content_ref_from_bytes(b"optional-ref-uniqueness");
    let some = preserves::Value::from(super::optional_ref_value(Some(&reference)));
    let none = preserves::Value::from(super::optional_ref_value(None));
    let bare = preserves::Value::from(super::string(&reference));
    assert_eq!(super::optional_content_ref_string(&some, "optional ref").expect("some"), Some(reference.clone()));
    assert_eq!(super::optional_content_ref_string(&none, "optional ref").expect("none"), None);
    let error = super::optional_content_ref_string(&bare, "optional ref").expect_err("bare string is not Some");
    assert!(error.to_string().contains("must be <none> or <some"));

    let spec = &super::EVIDENCE_CHAIN_SEGMENT_BUNDLE_BOUNDARY_SCHEMA;
    let index = boundary_field_index(spec, |field| matches!(field.kind, super::BoundaryFieldKind::OptionalRefRecord));
    let label = spec.fields[index].label;
    let wrapped = boundary_fixture_with_field(
        spec,
        index,
        super::record(label, vec![super::record("some", vec![super::string(&reference)])]),
    );
    assert!(super::validate_boundary_schema(&wrapped, spec).is_ok());
    let absent =
        boundary_fixture_with_field(spec, index, super::record(label, vec![super::record("none", Vec::new())]));
    assert!(super::validate_boundary_schema(&absent, spec).is_ok());
    let bare_boundary = boundary_fixture_with_field(spec, index, super::record(label, vec![super::string(&reference)]));
    assert!(super::validate_boundary_schema(&bare_boundary, spec).is_err());
}

#[hegel::test(test_cases = 32)]
fn hegel_optional_content_refs_reject_bare_and_uppercase_digests(tc: hegel::TestCase) {
    // r[verify molten.runtime_spine.canonical_preserves_identity_and_embedded_scan]
    let bytes = tc.draw(hegel::generators::binary().max_size(64));
    let reference = super::content_ref_from_bytes(&bytes);
    let some = preserves::Value::from(super::optional_ref_value(Some(&reference)));
    assert_eq!(super::optional_content_ref_string(&some, "optional ref").expect("some"), Some(reference.clone()));
    let bare = preserves::Value::from(super::string(&reference));
    assert!(super::optional_content_ref_string(&bare, "optional ref").is_err());

    let uppercase = format!("blake3:{}", reference.trim_start_matches("blake3:").to_ascii_uppercase());
    if uppercase != reference {
        let wrapped = preserves::Value::from(super::optional_ref_value(Some(&uppercase)));
        assert!(super::optional_content_ref_string(&wrapped, "optional ref").is_err());
    }
}

#[test]
fn field_schema_and_check_helpers_preserve_contract_messages() {
    let schema = preserves::Value::from(super::string("molten.demo.v1"));
    super::require_schema_field(&schema, "molten.demo.v1", FieldLabel("demo")).expect("matching schema");
    let unsupported =
        super::require_schema_field(&schema, "molten.other.v1", FieldLabel("demo")).expect_err("wrong schema");
    assert!(unsupported.to_string().contains("unsupported demo schema molten.demo.v1; expected molten.other.v1"));

    super::require_expected_schema(&schema, "molten.demo.v1", FieldLabel("demo schema")).expect("expected schema");
    let expected =
        super::require_expected_schema(&schema, "molten.other.v1", FieldLabel("demo schema")).expect_err("mismatch");
    assert!(expected.to_string().contains("expected demo schema molten.other.v1, got molten.demo.v1"));

    assert_eq!(super::required_u64_field(&preserves::Value::from(super::u64_value(7)), "count").expect("u64"), 7);
    assert!(
        super::required_u64_field(&schema, "count")
            .expect_err("not u64")
            .to_string()
            .contains("expected u64")
    );

    super::validate_non_empty("x", FieldLabel("field")).expect("non-empty");
    assert!(
        super::validate_non_empty("", FieldLabel("field"))
            .expect_err("empty")
            .to_string()
            .contains("field cannot be empty")
    );
    super::validate_non_blank("x", FieldLabel("field")).expect("non-blank");
    assert!(
        super::validate_non_blank("  ", FieldLabel("field"))
            .expect_err("blank")
            .to_string()
            .contains("field must not be empty")
    );

    assert_eq!(super::optional_string_value(None), super::record("none", Vec::new()));
    assert_eq!(super::optional_string_value(Some("hi")), super::record("some", vec![super::string("hi")]));
    assert_eq!(super::optional_u64_value(Some(3)), super::record("some", vec![super::u64_value(3)]));

    let pass_checks = preserves::Value::from(super::passing_checks_value(&["a", "b"]));
    let parsed_pass = super::parse_pass_checks(&pass_checks, "checks", FieldLabel("gate")).expect("pass checks");
    assert_eq!(parsed_pass, vec!["a".to_string(), "b".to_string()]);
    super::require_check_name(&parsed_pass, "a", FieldLabel("gate")).expect("present");
    assert!(
        super::require_check_name(&parsed_pass, "c", FieldLabel("gate"))
            .expect_err("missing")
            .to_string()
            .contains("gate missing c check")
    );

    let mixed = preserves::Value::from(super::checks_value(&[("a", "pass"), ("b", "fail")]));
    assert!(
        super::parse_pass_checks(&mixed, "checks", FieldLabel("gate"))
            .expect_err("fail status")
            .to_string()
            .contains("gate check b status is fail")
    );
    let status_names = super::parse_status_checks(&mixed, &["pass", "fail"], Some(4), "demo").expect("status checks");
    assert_eq!(status_names, vec!["a".to_string(), "b".to_string()]);
    let pairs = super::parse_check_pairs(&mixed, "checks", None, FieldLabel("demo")).expect("pairs");
    super::require_passing_check(&pairs, "a", FieldLabel("demo")).expect("passing");
    assert!(
        super::require_passing_check(&pairs, "b", FieldLabel("demo"))
            .expect_err("not passing")
            .to_string()
            .contains("demo missing passing b check")
    );
}
