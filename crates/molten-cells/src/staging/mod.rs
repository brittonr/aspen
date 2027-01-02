//! Floating reversible `storage-migration-recipe-v1` derivations verified before world promotion.
//!
//! Pairs a forward `storage-migration-recipe-v1` with an explicit inverse rollback recipe, executes
//! both in a shadow cell store (supporting both `explicit` and `lazy-on-read` migration modes),
//! validates both migration receipts via [`parse_receipt_value`], and proves that rolling back
//! restores the exact original `value_ref` and `schema_ref` before live world head promotion.

mod check;
#[cfg(test)]
mod tests;

pub use self::check::*;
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

/// Parameters for verifying a floating migration in a shadow store via
/// [`verify_floating_migration_before_promotion`].
pub struct ShadowVerifyInput<'a> {
    pub shadow_root: &'a Path,
    pub namespace: &'a str,
    pub key: &'a str,
    pub derivation: &'a FloatingMigrationDerivation,
    pub admission: &'a Admission,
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
        return Err(Failure::invalid_harness(
            "floating migration derivation requires distinct source and target schemas",
        ));
    }
    if rollback_recipe.source_schema_ref != forward_recipe.target_schema_ref
        || rollback_recipe.target_schema_ref != forward_recipe.source_schema_ref
    {
        return Err(Failure::invalid_harness(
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
    debug_assert_ne!(forward_recipe.source_schema_ref, forward_recipe.target_schema_ref);
    debug_assert_eq!(rollback_recipe.target_schema_ref, forward_recipe.source_schema_ref);

    Ok(FloatingMigrationDerivation {
        forward_recipe_value,
        rollback_recipe_value,
        forward_recipe,
        rollback_recipe,
        derivation_ref,
    })
}

/// Verify a [`FloatingMigrationDerivation`] inside an isolated shadow cell store prior to live
/// world promotion.
///
/// # Errors
/// Fails closed if forward migration, receipt parsing, rollback execution, or exact state
/// restoration fails.
// r[impl aspen.w9.floating_cell_migrations]
pub fn verify_floating_migration_before_promotion(
    input: ShadowVerifyInput<'_>,
    chunk_store: &dyn CellChunkStore,
) -> Result<ShadowRollbackProof> {
    let baseline = fetch_value_inner(GetValueInnerInput {
        root: input.shadow_root,
        namespace: input.namespace,
        key: input.key,
        expected_schema_ref: Some(&input.derivation.forward_recipe.source_schema_ref),
        admission: input.admission,
        migration_receipt_value: None,
        schema_compatibility_value: None,
        chunk_store,
    })?;
    let original_schema_ref = baseline.typed_ref.schema_ref.clone();
    let original_value_ref = baseline.typed_ref.value_ref.clone();

    let (migrated_value_ref, forward_receipt_ref, lazy_read_verified) = execute_shadow_forward(&input, chunk_store)?;
    let (restored_value_ref, rollback_receipt_ref) = execute_shadow_rollback(
        &input,
        BaselineRefs {
            schema_ref: &original_schema_ref,
            value_ref: &original_value_ref,
        },
        chunk_store,
    )?;

    let proof_value = build_shadow_proof_value(&ShadowProofBuildInput {
        namespace: input.namespace,
        key: input.key,
        derivation_ref: &input.derivation.derivation_ref,
        forward_recipe_ref: &input.derivation.forward_recipe.recipe_ref,
        rollback_recipe_ref: &input.derivation.rollback_recipe.recipe_ref,
        original_schema_ref: &original_schema_ref,
        target_schema_ref: &input.derivation.forward_recipe.target_schema_ref,
        original_value_ref: &original_value_ref,
        migrated_value_ref: &migrated_value_ref,
        restored_value_ref: &restored_value_ref,
        forward_receipt_ref: &forward_receipt_ref,
        rollback_receipt_ref: &rollback_receipt_ref,
        lazy_read_verified,
    });
    let proof_ref = canonical_hash(&proof_value)?;
    debug_assert_eq!(restored_value_ref, original_value_ref);
    debug_assert!(!proof_ref.is_empty());

    Ok(ShadowRollbackProof {
        namespace: input.namespace.to_string(),
        key: input.key.to_string(),
        derivation_ref: input.derivation.derivation_ref.clone(),
        forward_recipe_ref: input.derivation.forward_recipe.recipe_ref.clone(),
        rollback_recipe_ref: input.derivation.rollback_recipe.recipe_ref.clone(),
        original_schema_ref,
        target_schema_ref: input.derivation.forward_recipe.target_schema_ref.clone(),
        original_value_ref,
        migrated_value_ref,
        restored_value_ref,
        forward_receipt_ref,
        rollback_receipt_ref,
        lazy_read_verified,
        proof_ref,
        proof_value,
    })
}

fn execute_shadow_forward(
    input: &ShadowVerifyInput<'_>,
    chunk_store: &dyn CellChunkStore,
) -> Result<(String, String, bool)> {
    if input.derivation.forward_recipe.mode == "lazy-on-read" {
        let loaded = get_value_with_migration_and_chunk_store(
            MigrationGetInput {
                root: input.shadow_root,
                namespace: input.namespace,
                key: input.key,
                expected_schema_ref: &input.derivation.forward_recipe.target_schema_ref,
                migration_recipe_value: &input.derivation.forward_recipe_value,
                admission: input.admission,
            },
            chunk_store,
        )?;
        let receipt = parse_receipt_value(&loaded.receipt_value, None)?;
        if receipt.decision != "pass" {
            return Err(Failure::invalid_harness("shadow lazy-on-read forward migration receipt did not pass"));
        }
        Ok((loaded.typed_ref.value_ref, receipt.receipt_ref, true))
    } else {
        let migrated = migrate_value_with_chunk_store(
            MigrateValueInput {
                root: input.shadow_root,
                namespace: input.namespace,
                key: input.key,
                migration_recipe_value: &input.derivation.forward_recipe_value,
                admission: input.admission,
            },
            chunk_store,
        )?;
        let receipt = parse_receipt_value(&migrated.receipt_value, None)?;
        if receipt.decision != "pass" || receipt.operation != MIGRATION_OPERATION {
            return Err(Failure::invalid_harness("shadow explicit forward migration receipt did not pass"));
        }
        Ok((migrated.new_value_ref, receipt.receipt_ref, false))
    }
}

struct BaselineRefs<'a> {
    schema_ref: &'a str,
    value_ref: &'a str,
}

fn execute_shadow_rollback(
    input: &ShadowVerifyInput<'_>,
    baseline: BaselineRefs<'_>,
    chunk_store: &dyn CellChunkStore,
) -> Result<(String, String)> {
    let rolled_back = migrate_value_with_chunk_store(
        MigrateValueInput {
            root: input.shadow_root,
            namespace: input.namespace,
            key: input.key,
            migration_recipe_value: &input.derivation.rollback_recipe_value,
            admission: input.admission,
        },
        chunk_store,
    )?;
    let rollback_receipt = parse_receipt_value(&rolled_back.receipt_value, None)?;
    if rollback_receipt.decision != "pass" || rollback_receipt.operation != MIGRATION_OPERATION {
        return Err(Failure::invalid_harness("shadow rollback migration receipt did not pass"));
    }

    let restored = fetch_value_inner(GetValueInnerInput {
        root: input.shadow_root,
        namespace: input.namespace,
        key: input.key,
        expected_schema_ref: Some(baseline.schema_ref),
        admission: input.admission,
        migration_receipt_value: Some(&rolled_back.receipt_value),
        schema_compatibility_value: None,
        chunk_store,
    })?;
    if restored.typed_ref.schema_ref != baseline.schema_ref {
        return Err(Failure::invalid_harness("shadow rollback failed to restore original schema_ref"));
    }
    if restored.typed_ref.value_ref != baseline.value_ref {
        return Err(Failure::invalid_harness("shadow rollback value_ref diverged from original baseline"));
    }
    debug_assert_eq!(restored.typed_ref.schema_ref, baseline.schema_ref);
    debug_assert_eq!(restored.typed_ref.value_ref, baseline.value_ref);
    Ok((restored.typed_ref.value_ref, rollback_receipt.receipt_ref))
}
