use super::*;

struct InlineOnlyChunkStore;

impl CellChunkStore for InlineOnlyChunkStore {
    fn put_bytes(
        &self,
        _chunk_root: &Path,
        _object_kind: &str,
        _bytes: &[u8],
        _chunk_size: u64,
    ) -> Result<CellChunkPut> {
        Err(MoltenError::invalid_harness("chunk store not expected for inline test payload"))
    }

    fn read_object(&self, _chunk_root: &Path, _manifest_ref: &str) -> Result<CellChunkRead> {
        Err(MoltenError::invalid_harness("chunk store not expected for inline test payload"))
    }
}

fn test_ref(label: &str) -> String {
    molten_preserves_shell::content_ref_from_bytes(label.as_bytes())
}

// r[verify aspen.w9.floating_cell_migrations]
#[test]
fn floating_reversible_migration_proves_forward_lazy_and_rollback_before_promotion() {
    let shadow_dir = tempfile::tempdir().expect("tempdir");
    let admission = Admission::local_fixture("wave9-floating-migration");
    let value = molten_preserves_shell::parse_text("<account \"aspen\" 42>").expect("value");
    let put = put_value_with_chunk_store(
        shadow_dir.path(),
        &PutInput {
            namespace: "accounts".to_string(),
            key: "aspen".to_string(),
            schema_ref: None,
            value,
            producer_ref: test_ref("producer-v1"),
            policy_refs: vec![test_ref("policy-v1")],
            evidence_refs: vec![test_ref("evidence-v1")],
            admission: admission.clone(),
        },
        &InlineOnlyChunkStore,
    )
    .expect("put baseline");

    let target_schema_ref = test_ref("account-schema-v2");
    let derivation = float_reversible_migration_derivation(
        &MigrationRecipeInput {
            source_schema_ref: put.schema_ref.clone(),
            target_schema_ref: target_schema_ref.clone(),
            transformer_ref: test_ref("transformer-v1-to-v2"),
            transformer_kind: "schema-rename".to_string(),
            mode: "lazy-on-read".to_string(),
            policy_refs: vec![test_ref("migration-policy-v1")],
            evidence_refs: vec![test_ref("migration-evidence-v1")],
        },
        &MigrationRecipeInput {
            source_schema_ref: target_schema_ref,
            target_schema_ref: put.schema_ref.clone(),
            transformer_ref: test_ref("transformer-v2-to-v1-rollback"),
            transformer_kind: "schema-rename".to_string(),
            mode: "explicit".to_string(),
            policy_refs: vec![test_ref("migration-policy-v1")],
            evidence_refs: vec![test_ref("migration-rollback-evidence-v1")],
        },
    )
    .expect("float reversible derivation");

    let proof = verify_floating_migration_before_promotion(
        ShadowVerifyInput {
            shadow_root: shadow_dir.path(),
            namespace: "accounts",
            key: "aspen",
            derivation: &derivation,
            admission: &admission,
        },
        &InlineOnlyChunkStore,
    )
    .expect("shadow rollback proof");

    assert!(proof.lazy_read_verified);
    assert_eq!(proof.original_value_ref, put.value_ref);
    assert_eq!(proof.restored_value_ref, put.value_ref);
    verify_shadow_rollback_proof(&proof).expect("verify shadow rollback proof");

    let mut tampered = proof;
    tampered.restored_value_ref = test_ref("corrupted-value");
    assert!(verify_shadow_rollback_proof(&tampered).is_err());
}

// r[verify aspen.w9.floating_cell_migrations]
#[test]
fn non_reversible_migration_pair_fails_closed() {
    let s1 = test_ref("schema-v1");
    let s2 = test_ref("schema-v2");
    let s3 = test_ref("schema-v3-wrong-rollback");

    let result = float_reversible_migration_derivation(
        &MigrationRecipeInput {
            source_schema_ref: s1,
            target_schema_ref: s2.clone(),
            transformer_ref: test_ref("tx-fwd"),
            transformer_kind: "identity".to_string(),
            mode: "explicit".to_string(),
            policy_refs: vec![test_ref("policy")],
            evidence_refs: vec![test_ref("evidence")],
        },
        &MigrationRecipeInput {
            source_schema_ref: s2,
            target_schema_ref: s3,
            transformer_ref: test_ref("tx-rev"),
            transformer_kind: "identity".to_string(),
            mode: "explicit".to_string(),
            policy_refs: vec![test_ref("policy")],
            evidence_refs: vec![test_ref("evidence")],
        },
    );
    assert!(result.is_err());
}
