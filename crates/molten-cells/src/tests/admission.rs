use super::*;

pub(super) fn assert_alternate_case(root: &Path, put: &Put, shape: IoValue, admission: &Admission) {
    let unique_expected_schema_ref = test_ref("unique-expected-schema");
    let actual = parsed_id(
        molten_descriptor::MODE_UNIQUE,
        put.schema_ref.clone(),
        shape.clone(),
        "actual-unique",
        "actual unique identity",
    );
    let expected = parsed_id(
        molten_descriptor::MODE_UNIQUE,
        unique_expected_schema_ref.clone(),
        shape,
        "expected-unique",
        "expected unique identity",
    );
    let mismatch = compatible(expected.clone(), actual.clone(), None, "unique mismatch");
    let error = get_value_with_schema_compatibility(SchemaCompatibilityGetInput {
        root,
        namespace: "profiles",
        key: "alice",
        expected_schema_ref: &unique_expected_schema_ref,
        schema_compatibility_value: &mismatch,
        admission,
    })
    .expect_err("unique mismatch denied");
    assert!(error.to_string().contains("schema ref"), "{error}");

    let binding = parsed_binding(&put.schema_ref, &unique_expected_schema_ref);
    let admitted = compatible(expected, actual, Some(binding), "alias compatibility");
    get_value_with_schema_compatibility(SchemaCompatibilityGetInput {
        root,
        namespace: "profiles",
        key: "alice",
        expected_schema_ref: &unique_expected_schema_ref,
        schema_compatibility_value: &admitted,
        admission,
    })
    .expect("alias load admitted");
}

pub(super) fn parsed_id(
    mode: &str,
    schema_ref: String,
    shape: IoValue,
    metadata_label: &str,
    context: &str,
) -> molten_descriptor::Identity {
    let value = molten_descriptor::identity_value(&molten_descriptor::IdentityInput {
        mode: mode.to_string(),
        schema_ref,
        shape,
        brand_ref: None,
        metadata_refs: vec![test_ref(metadata_label)],
        policy_refs: vec![test_ref("schema-policy")],
        evidence_refs: vec![test_ref("schema-evidence")],
    })
    .expect(context);
    molten_descriptor::parse_identity(&value).expect(context)
}

pub(super) fn compatible(
    expected: molten_descriptor::Identity,
    actual: molten_descriptor::Identity,
    alias: Option<molten_descriptor::Alias>,
    context: &str,
) -> IoValue {
    molten_descriptor::compatibility_decision_value(&molten_descriptor::CompatibilityInput {
        expected,
        actual,
        alias,
        migration_ref: None,
        policy_refs: vec![test_ref("compat-policy")],
        evidence_refs: vec![test_ref("compat-evidence")],
        deny_by_policy: false,
    })
    .expect(context)
}

pub(super) fn parsed_binding(from_schema_ref: &str, to_schema_ref: &str) -> molten_descriptor::Alias {
    let value = molten_descriptor::alias_value(&molten_descriptor::AliasInput {
        from_schema_ref: from_schema_ref.to_string(),
        to_schema_ref: to_schema_ref.to_string(),
        scope: "storage".to_string(),
        policy_refs: vec![test_ref("alias-policy")],
        evidence_refs: vec![test_ref("alias-evidence")],
    })
    .expect("alias");
    molten_descriptor::parse_alias(&value).expect("parse alias")
}

#[test]
pub(super) fn large_values_use_chunk_backed_content_refs() {
    let root = temp_dir("typed-storage-large");
    let chunk_store = InMemoryCellChunkStore::default();
    let large = "x".repeat(INLINE_VALUE_LIMIT + 128);
    let value = IoValue::new(large.clone());
    let put = put_value_with_chunk_store(
        &root,
        &PutInput {
            namespace: "large".to_string(),
            key: "payload".to_string(),
            schema_ref: None,
            value,
            producer_ref: test_ref("producer"),
            policy_refs: vec![test_ref("policy")],
            evidence_refs: vec![test_ref("evidence")],
            admission: Admission::local_fixture("large"),
        },
        &chunk_store,
    )
    .expect("put large");
    let parsed = parse_entry_ref_value(&put.typed_ref_value).expect("parse typed ref");
    let Payload::ContentRef { manifest_ref, .. } = &parsed.payload else {
        panic!("large typed storage value must use chunk manifest ref");
    };
    assert_eq!(chunk_store.object_kind(manifest_ref).as_deref(), Some("typed-storage-value"));
    let get = get_value_with_chunk_store(
        &root,
        "large",
        "payload",
        Some(&put.schema_ref),
        &Admission::local_fixture("large"),
        &chunk_store,
    )
    .expect("get large");
    assert_eq!(get.value.as_string().expect("string").as_ref(), large);

    chunk_store.tamper(manifest_ref, b"tampered");
    let error = get_value_with_chunk_store(
        &root,
        "large",
        "payload",
        Some(&put.schema_ref),
        &Admission::local_fixture("large"),
        &chunk_store,
    )
    .expect_err("tampered chunk denies before typed storage load");
    let message = error.to_string();
    let is_integrity_boundary_mentioned = message.contains("chunk") || message.contains("hash");
    assert!(is_integrity_boundary_mentioned, "{message}");
}

#[test]
pub(super) fn storage_admission_denies_missing_schema_unadmitted_decoder_and_function_payloads() {
    let missing_schema = typed_ref_fixture(
        record("schema-ref", vec![record("none", Vec::new())]),
        default_typed_ref_checks(),
        Vec::new(),
    );
    let error = parse_entry_ref_value(&missing_schema).expect_err("missing schema ref denied");
    assert!(error.to_string().contains("schema-ref"), "{error}");

    let decoder_ref = test_ref("decoder-artifact");
    let unadmitted_decoder = typed_ref_fixture(
        record("schema-ref", vec![string(test_ref("schema"))]),
        &[
            "typed-durable-ref",
            "schema-ref-binding",
            "schema-identity-binding",
            "value-ref-binding",
            "producer-artifact-binding",
            "retention-binding",
            "provenance-binding",
            "handle-not-authority",
        ],
        vec![decoder_ref],
    );
    let error = parse_entry_ref_value(&unadmitted_decoder).expect_err("unadmitted decoder denied");
    assert!(error.to_string().contains("decoder-artifact-admission"), "{error}");

    let root = temp_dir("typed-storage-function-deny");
    let function_payload = molten_preserves_shell::parse_text("<decoder <serialized-function \"opaque\">>")
        .expect("parse function payload");
    let error = put_value(&root, &PutInput {
        namespace: "profiles".to_string(),
        key: "decoder".to_string(),
        schema_ref: None,
        value: function_payload,
        producer_ref: test_ref("producer"),
        policy_refs: vec![test_ref("policy")],
        evidence_refs: vec![test_ref("evidence")],
        admission: Admission::local_fixture("function-deny"),
    })
    .expect_err("serialized function denied");
    assert!(error.to_string().contains("serialized function"), "{error}");
}

#[test]
pub(super) fn storage_refs_do_not_mint_authority_from_snapshots() {
    let root = temp_dir("typed-storage-authority");
    let value = molten_preserves_shell::parse_text("<snapshot [\"state\"]>").expect("parse snapshot");
    let put = put_value(&root, &PutInput {
        namespace: "snapshots".to_string(),
        key: "actor".to_string(),
        schema_ref: None,
        value,
        producer_ref: test_ref("producer"),
        policy_refs: vec![test_ref("policy")],
        evidence_refs: vec![test_ref("evidence")],
        admission: Admission::local_fixture("authority"),
    })
    .expect("put snapshot");
    let missing_authority = Admission {
        actor_ref: test_ref("actor"),
        capability_ref: "not-a-ref".to_string(),
        policy_ref: test_ref("policy"),
        resource_refs: vec![test_ref("resource")],
        evidence_refs: vec![test_ref("evidence")],
    };
    let error = get_value(&root, "snapshots", "actor", Some(&put.schema_ref), &missing_authority)
        .expect_err("bad authority denied");
    assert!(error.to_string().contains("capability"));
}

// Durable typed-storage writes cost about 1.2 s per case under parallel tests and up to 5 s when
// the CI builder is saturated (16 cases took 20 s; 8 cases took 38 s). Hegel's TooSlow window (10
// valid cases in 30 s) is therefore load-dependent. The run is bounded explicitly instead: 8
// derandomized cases with TooSlow suppressed.
#[hegel::test(
    test_cases = 8,
    derandomize = true,
    database = None,
    suppress_health_check = [hegel::HealthCheck::TooSlow]
)]
pub(super) fn hegel_entry_ref_hashes_schema_and_revision_are_stable(tc: hegel::TestCase) {
    let salt = tc.draw(hegel::generators::integers::<u64>().min_value(0).max_value(1_000_000));
    let root = temp_dir("typed-storage-hegel");
    let value = IoValue::new(format!("value-{salt}"));
    let input = PutInput {
        namespace: format!("ns-{salt}"),
        key: format!("key-{salt}"),
        schema_ref: None,
        value: value.clone(),
        producer_ref: test_ref(&format!("producer-{salt}")),
        policy_refs: vec![test_ref(&format!("policy-{salt}"))],
        evidence_refs: vec![test_ref(&format!("evidence-{salt}"))],
        admission: Admission::local_fixture(&format!("hegel-{salt}")),
    };
    let first = put_value(&root, &input).expect("first put");
    let first_ref = parse_entry_ref_value(&first.typed_ref_value).expect("first ref");
    assert_eq!(first.schema_ref, inferred_schema_ref(&value).expect("schema ref"));
    assert_eq!(first_ref.revision, 1);
    let loaded =
        get_value(&root, &input.namespace, &input.key, Some(&first.schema_ref), &input.admission).expect("load first");
    assert_eq!(canonical_hash(&loaded.value).expect("loaded value ref"), first.value_ref);
    let second = put_value(&root, &input).expect("second put");
    let second_ref = parse_entry_ref_value(&second.typed_ref_value).expect("second ref");
    assert_eq!(second_ref.revision, 2);
    assert_ne!(first.storage_ref, second.storage_ref);
    assert_eq!(first.value_ref, second.value_ref);

    let target_schema_ref = test_ref(&format!("target-schema-{salt}"));
    let recipe = migration_recipe_value(&MigrationRecipeInput {
        source_schema_ref: second.schema_ref.clone(),
        target_schema_ref: target_schema_ref.clone(),
        transformer_ref: test_ref(&format!("transformer-{salt}")),
        transformer_kind: "identity".to_string(),
        mode: "explicit".to_string(),
        policy_refs: vec![test_ref(&format!("migration-policy-{salt}"))],
        evidence_refs: vec![test_ref(&format!("migration-evidence-{salt}"))],
    })
    .expect("migration recipe");
    let migrated = migrate_value(&root, &input.namespace, &input.key, &recipe, &input.admission).expect("migrate");
    assert_eq!(migrated.old_value_ref, second.value_ref);
    assert_eq!(migrated.new_value_ref, second.value_ref);
    let migrated_ref = parse_entry_ref_value(&migrated.typed_ref_value).expect("migrated ref");
    assert_eq!(migrated_ref.schema_ref, target_schema_ref);
    assert_eq!(migrated_ref.revision, 3);
    let receipt = parse_receipt_value(&migrated.receipt_value, None).expect("migration receipt");
    assert!(receipt.checks.contains(&"migration-trace".to_string()));
    assert!(receipt.checks.contains(&"result-value-hash".to_string()));
}

pub(super) fn typed_ref_fixture(schema_field: IoValue, checks: &[&str], decoder_artifact_refs: Vec<String>) -> IoValue {
    record("typed-storage-ref-v1", vec![
        string(molten_preserves_shell::TYPED_STORAGE_REF_SCHEMA),
        record("namespace", vec![string("fixture")]),
        record("key", vec![string("value")]),
        schema_field,
        record("value-ref", vec![string(test_ref("value"))]),
        record("payload", vec![record("inline", vec![u64_value(0)])]),
        record("producer", vec![string(test_ref("producer"))]),
        refs_record("policy", &[test_ref("policy")]),
        refs_record("evidence", &[test_ref("evidence")]),
        record("revision", vec![u64_value(1)]),
        record("authority", vec![
            string(test_ref("actor")),
            string(test_ref("capability")),
            string(test_ref("effect-handle")),
        ]),
        checks_value(checks),
        record("schema-identity", vec![string(SCHEMA_IDENTITY_MODE_INFERRED_PRESERVES_CLASS)]),
        refs_record("consumers", &[]),
        record("handler-profile", vec![string(STORAGE_HANDLER_PROFILE_REDB)]),
        refs_record("capabilities", &[test_ref("capability")]),
        refs_record("retention", &[test_ref("retention")]),
        refs_record("provenance", &[test_ref("provenance")]),
        refs_record("decoder-artifacts", &decoder_artifact_refs),
    ])
}
