use super::*;

pub(crate) fn typed_ref_fixture(schema_field: IoValue, checks: &[&str], decoder_artifact_refs: Vec<String>) -> IoValue {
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
