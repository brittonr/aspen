//! Floating reversible `storage-migration-recipe-v1` derivations verified before world promotion.
//!
//! Pairs a forward `storage-migration-recipe-v1` with an explicit inverse rollback recipe, executes
//! both in a shadow cell store (supporting both `explicit` and `lazy-on-read` migration modes),
//! validates both migration receipts via [`parse_receipt_value`], and proves that rolling back
//! restores the exact original `value_ref` and `schema_ref` before live world head promotion.

use super::*;

/// Schema tag for canonical floating migration shadow-rollback proofs.
pub const FLOATING_MIGRATION_PROOF_SCHEMA_V1: &str = "molten.floating-cell-migration-proof.v1";

/// Canonical Preserves record label for floating migration shadow-rollback proofs.
pub const FLOATING_MIGRATION_PROOF_RECORD: &str = "molten-floating-cell-migration-proof-v1";

/// Reversible pair of validated `storage-migration-recipe-v1` derivations floated before promotion.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FloatingMigrationDerivation {
    pub forward_recipe_value: IoValue,
    pub rollback_recipe_value: IoValue,
    pub forward_recipe: MigrationRecipe,
    pub rollback_recipe: MigrationRecipe,
    pub derivation_ref: String,
}

/// Verified shadow execution + rollback proof required prior to live `molten-world-promotion`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShadowRollbackProof {
    pub namespace: String,
    pub key: String,
    pub derivation_ref: String,
    pub forward_recipe_ref: String,
    pub rollback_recipe_ref: String,
    pub original_schema_ref: String,
    pub target_schema_ref: String,
    pub original_value_ref: String,
    pub migrated_value_ref: String,
    pub restored_value_ref: String,
    pub forward_receipt_ref: String,
    pub rollback_receipt_ref: String,
    pub lazy_read_verified: bool,
    pub proof_ref: String,
    pub proof_value: IoValue,
}

/// Construct and validate a reversible floating `storage-migration-recipe-v1` derivation pair.
///
/// Enforces:
/// - Both forward and rollback recipes pass full [`parse_migration_recipe_value`] admission (no
///   executable authority markers, explicit `rollback` ref, `test-evidence`, `lineage`, `policy`).
/// - Forward migrates `S1 -> S2` (`S1 != S2`) and rollback strictly inverts `S2 -> S1`.
///
/// # Errors
/// Fails closed if either recipe is malformed or if the pair is not strictly reversible.
// r[impl aspen.w9.floating_cell_migrations]
pub fn float_reversible_migration_derivation(
    forward_input: &MigrationRecipeInput,
    rollback_input: &MigrationRecipeInput,
) -> Result<FloatingMigrationDerivation> {
    let forward_recipe_value = migration_recipe_value(forward_input)?;
    let rollback_recipe_value = migration_recipe_value(rollback_input)?;
    let forward_recipe = parse_migration_recipe_value(&forward_recipe_value)?;
    let rollback_recipe = parse_migration_recipe_value(&rollback_recipe_value)?;

    if forward_recipe.source_schema_ref == forward_recipe.target_schema_ref {
        return Err(MoltenError::invalid_harness(
            "floating migration derivation requires distinct source and target schemas",
        ));
    }
    if rollback_recipe.source_schema_ref != forward_recipe.target_schema_ref
        || rollback_recipe.target_schema_ref != forward_recipe.source_schema_ref
    {
        return Err(MoltenError::invalid_harness(
            "floating migration rollback recipe does not invert forward source/target schemas",
        ));
    }

    let pair_value = record("floating-migration-derivation-v1", vec![
        string(FLOATING_MIGRATION_PROOF_SCHEMA_V1),
        record("forward-recipe-ref", vec![string(&forward_recipe.recipe_ref)]),
        record("rollback-recipe-ref", vec![string(&rollback_recipe.recipe_ref)]),
        record("source-schema-ref", vec![string(&forward_recipe.source_schema_ref)]),
        record("target-schema-ref", vec![string(&forward_recipe.target_schema_ref)]),
    ]);
    let derivation_ref = canonical_hash(&pair_value)?;

    Ok(FloatingMigrationDerivation {
        forward_recipe_value,
        rollback_recipe_value,
        forward_recipe,
        rollback_recipe,
        derivation_ref,
    })
}

/// Verify a [`FloatingMigrationDerivation`] inside an isolated shadow cell store prior to live
/// world promotion:
/// 1. Reads the baseline cell at `original_schema_ref` and records `original_value_ref`.
/// 2. Executes the forward migration (`lazy-on-read` via
///    [`get_value_with_migration_and_chunk_store`] or `explicit` via
///    [`migrate_value_with_chunk_store`]) and validates the forward [`Receipt`].
/// 3. Executes the inverse rollback recipe via [`migrate_value_with_chunk_store`], validates the
///    rollback [`Receipt`], and reads back at `original_schema_ref`.
/// 4. Proves `restored_value_ref == original_value_ref` and emits a canonical
///    [`ShadowRollbackProof`].
///
/// # Errors
/// Fails closed if forward migration, receipt parsing, rollback execution, or exact state
/// restoration fails.
/// Parameters for verifying a floating migration in a shadow store via
/// [`verify_floating_migration_before_promotion`].
pub struct ShadowVerifyInput<'a> {
    pub shadow_root: &'a Path,
    pub namespace: &'a str,
    pub key: &'a str,
    pub derivation: &'a FloatingMigrationDerivation,
    pub admission: &'a Admission,
}

// r[impl aspen.w9.floating_cell_migrations]
pub fn verify_floating_migration_before_promotion(
    input: ShadowVerifyInput<'_>,
    chunk_store: &dyn CellChunkStore,
) -> Result<ShadowRollbackProof> {
    let ShadowVerifyInput {
        shadow_root,
        namespace,
        key,
        derivation,
        admission,
    } = input;
    let baseline = get_value_inner(GetValueInnerInput {
        root: shadow_root,
        namespace,
        key,
        expected_schema_ref: Some(&derivation.forward_recipe.source_schema_ref),
        admission,
        migration_receipt_value: None,
        schema_compatibility_value: None,
        chunk_store,
    })?;
    let original_schema_ref = baseline.typed_ref.schema_ref.clone();
    let original_value_ref = baseline.typed_ref.value_ref.clone();

    let (migrated_value_ref, forward_receipt_ref, lazy_read_verified) =
        if derivation.forward_recipe.mode == "lazy-on-read" {
            let loaded = get_value_with_migration_and_chunk_store(
                MigrationGetInput {
                    root: shadow_root,
                    namespace,
                    key,
                    expected_schema_ref: &derivation.forward_recipe.target_schema_ref,
                    migration_recipe_value: &derivation.forward_recipe_value,
                    admission,
                },
                chunk_store,
            )?;
            let receipt = parse_receipt_value(&loaded.receipt_value, None)?;
            if receipt.decision != "pass" {
                return Err(MoltenError::invalid_harness("shadow lazy-on-read forward migration receipt did not pass"));
            }
            (loaded.typed_ref.value_ref, receipt.receipt_ref, true)
        } else {
            let migrated = migrate_value_with_chunk_store(
                shadow_root,
                namespace,
                key,
                &derivation.forward_recipe_value,
                admission,
                chunk_store,
            )?;
            let receipt = parse_receipt_value(&migrated.receipt_value, None)?;
            if receipt.decision != "pass" || receipt.operation != MIGRATION_OPERATION {
                return Err(MoltenError::invalid_harness("shadow explicit forward migration receipt did not pass"));
            }
            (migrated.new_value_ref, receipt.receipt_ref, false)
        };

    // Execute inverse rollback recipe in shadow store.
    let rolled_back = migrate_value_with_chunk_store(
        shadow_root,
        namespace,
        key,
        &derivation.rollback_recipe_value,
        admission,
        chunk_store,
    )?;
    let rollback_receipt = parse_receipt_value(&rolled_back.receipt_value, None)?;
    if rollback_receipt.decision != "pass" || rollback_receipt.operation != MIGRATION_OPERATION {
        return Err(MoltenError::invalid_harness("shadow rollback migration receipt did not pass"));
    }

    // Read back under original schema ref and verify exact value_ref restoration.
    let restored = get_value_inner(GetValueInnerInput {
        root: shadow_root,
        namespace,
        key,
        expected_schema_ref: Some(&original_schema_ref),
        admission,
        migration_receipt_value: Some(&rolled_back.receipt_value),
        schema_compatibility_value: None,
        chunk_store,
    })?;
    if restored.typed_ref.schema_ref != original_schema_ref {
        return Err(MoltenError::invalid_harness("shadow rollback failed to restore original schema_ref"));
    }
    if restored.typed_ref.value_ref != original_value_ref {
        return Err(MoltenError::invalid_harness("shadow rollback value_ref diverged from original baseline"));
    }

    let proof_value = build_shadow_proof_value(&ShadowProofBuildInput {
        namespace,
        key,
        derivation_ref: &derivation.derivation_ref,
        forward_recipe_ref: &derivation.forward_recipe.recipe_ref,
        rollback_recipe_ref: &derivation.rollback_recipe.recipe_ref,
        original_schema_ref: &original_schema_ref,
        target_schema_ref: &derivation.forward_recipe.target_schema_ref,
        original_value_ref: &original_value_ref,
        migrated_value_ref: &migrated_value_ref,
        restored_value_ref: &restored.typed_ref.value_ref,
        forward_receipt_ref: &forward_receipt_ref,
        rollback_receipt_ref: &rollback_receipt.receipt_ref,
        lazy_read_verified,
    });
    let proof_ref = canonical_hash(&proof_value)?;

    Ok(ShadowRollbackProof {
        namespace: namespace.to_string(),
        key: key.to_string(),
        derivation_ref: derivation.derivation_ref.clone(),
        forward_recipe_ref: derivation.forward_recipe.recipe_ref.clone(),
        rollback_recipe_ref: derivation.rollback_recipe.recipe_ref.clone(),
        original_schema_ref,
        target_schema_ref: derivation.forward_recipe.target_schema_ref.clone(),
        original_value_ref,
        migrated_value_ref,
        restored_value_ref: restored.typed_ref.value_ref,
        forward_receipt_ref,
        rollback_receipt_ref: rollback_receipt.receipt_ref,
        lazy_read_verified,
        proof_ref,
        proof_value,
    })
}

/// Fail-closed verification of a [`ShadowRollbackProof`] before world promotion.
///
/// # Errors
/// Fails closed if rollback restoration did not preserve `original_value_ref`, any content ref is
/// malformed, or canonical Preserves hash verification fails.
pub fn verify_shadow_rollback_proof(proof: &ShadowRollbackProof) -> Result<()> {
    validate_namespace_key(&proof.namespace, &proof.key)?;
    require_ref(&proof.derivation_ref, "derivation_ref")?;
    require_ref(&proof.forward_recipe_ref, "forward_recipe_ref")?;
    require_ref(&proof.rollback_recipe_ref, "rollback_recipe_ref")?;
    require_ref(&proof.original_schema_ref, "original_schema_ref")?;
    require_ref(&proof.target_schema_ref, "target_schema_ref")?;
    require_ref(&proof.original_value_ref, "original_value_ref")?;
    require_ref(&proof.migrated_value_ref, "migrated_value_ref")?;
    require_ref(&proof.restored_value_ref, "restored_value_ref")?;
    require_ref(&proof.forward_receipt_ref, "forward_receipt_ref")?;
    require_ref(&proof.rollback_receipt_ref, "rollback_receipt_ref")?;
    require_ref(&proof.proof_ref, "proof_ref")?;

    if proof.original_schema_ref == proof.target_schema_ref {
        return Err(MoltenError::invalid_harness(
            "shadow rollback proof requires distinct original and target schemas",
        ));
    }
    if proof.original_value_ref != proof.restored_value_ref {
        return Err(MoltenError::invalid_harness(
            "shadow rollback proof failed: restored_value_ref != original_value_ref",
        ));
    }
    let expected_value = build_shadow_proof_value(&ShadowProofBuildInput {
        namespace: &proof.namespace,
        key: &proof.key,
        derivation_ref: &proof.derivation_ref,
        forward_recipe_ref: &proof.forward_recipe_ref,
        rollback_recipe_ref: &proof.rollback_recipe_ref,
        original_schema_ref: &proof.original_schema_ref,
        target_schema_ref: &proof.target_schema_ref,
        original_value_ref: &proof.original_value_ref,
        migrated_value_ref: &proof.migrated_value_ref,
        restored_value_ref: &proof.restored_value_ref,
        forward_receipt_ref: &proof.forward_receipt_ref,
        rollback_receipt_ref: &proof.rollback_receipt_ref,
        lazy_read_verified: proof.lazy_read_verified,
    });
    if expected_value != proof.proof_value {
        return Err(MoltenError::invalid_harness("shadow rollback proof Preserves value tampered"));
    }
    let recomputed_ref = canonical_hash(&proof.proof_value)?;
    if recomputed_ref != proof.proof_ref {
        return Err(MoltenError::invalid_harness("shadow rollback proof_ref hash mismatch"));
    }
    Ok(())
}

struct ShadowProofBuildInput<'a> {
    namespace: &'a str,
    key: &'a str,
    derivation_ref: &'a str,
    forward_recipe_ref: &'a str,
    rollback_recipe_ref: &'a str,
    original_schema_ref: &'a str,
    target_schema_ref: &'a str,
    original_value_ref: &'a str,
    migrated_value_ref: &'a str,
    restored_value_ref: &'a str,
    forward_receipt_ref: &'a str,
    rollback_receipt_ref: &'a str,
    lazy_read_verified: bool,
}

fn build_shadow_proof_value(input: &ShadowProofBuildInput<'_>) -> IoValue {
    record(FLOATING_MIGRATION_PROOF_RECORD, vec![
        string(FLOATING_MIGRATION_PROOF_SCHEMA_V1),
        record("namespace", vec![string(input.namespace)]),
        record("key", vec![string(input.key)]),
        record("derivation-ref", vec![string(input.derivation_ref)]),
        record("forward-recipe-ref", vec![string(input.forward_recipe_ref)]),
        record("rollback-recipe-ref", vec![string(input.rollback_recipe_ref)]),
        record("original-schema-ref", vec![string(input.original_schema_ref)]),
        record("target-schema-ref", vec![string(input.target_schema_ref)]),
        record("original-value-ref", vec![string(input.original_value_ref)]),
        record("migrated-value-ref", vec![string(input.migrated_value_ref)]),
        record("restored-value-ref", vec![string(input.restored_value_ref)]),
        record("forward-receipt-ref", vec![string(input.forward_receipt_ref)]),
        record("rollback-receipt-ref", vec![string(input.rollback_receipt_ref)]),
        record("lazy-read-verified", vec![string(if input.lazy_read_verified { "true" } else { "false" })]),
        checks_value(&[
            "forward-migration-verified",
            "rollback-migration-verified",
            "restored-value-hash-exact",
            "receipt-verified",
        ]),
    ])
}

#[cfg(test)]
mod tests {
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

        // Tampering with restored_value_ref fails closed.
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
}
