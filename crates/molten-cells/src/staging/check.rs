use super::*;

/// Fail-closed verification of a [`ShadowRollbackProof`] before world promotion.
///
/// # Errors
/// Fails closed if rollback restoration did not preserve `original_value_ref`, any content ref is
/// malformed, or canonical Preserves hash verification fails.
pub fn verify_shadow_rollback_proof(proof: &ShadowRollbackProof) -> Result<()> {
    validate_namespace_key(KeySlot {
        namespace: &proof.namespace,
        key: &proof.key,
    })?;
    for (reference, label) in [
        (&proof.derivation_ref, "derivation_ref"),
        (&proof.forward_recipe_ref, "forward_recipe_ref"),
        (&proof.rollback_recipe_ref, "rollback_recipe_ref"),
        (&proof.original_schema_ref, "original_schema_ref"),
        (&proof.target_schema_ref, "target_schema_ref"),
        (&proof.original_value_ref, "original_value_ref"),
        (&proof.migrated_value_ref, "migrated_value_ref"),
        (&proof.restored_value_ref, "restored_value_ref"),
        (&proof.forward_receipt_ref, "forward_receipt_ref"),
        (&proof.rollback_receipt_ref, "rollback_receipt_ref"),
        (&proof.proof_ref, "proof_ref"),
    ] {
        require_ref(reference, molten_preserves_shell::FieldLabel(label))?;
    }

    if proof.original_schema_ref == proof.target_schema_ref {
        return Err(Failure::invalid_harness("shadow rollback proof requires distinct original and target schemas"));
    }
    if proof.original_value_ref != proof.restored_value_ref {
        return Err(Failure::invalid_harness("shadow rollback proof failed: restored_value_ref != original_value_ref"));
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
        return Err(Failure::invalid_harness("shadow rollback proof Preserves value tampered"));
    }
    let recomputed_ref = canonical_hash(&proof.proof_value)?;
    if recomputed_ref != proof.proof_ref {
        return Err(Failure::invalid_harness("shadow rollback proof_ref hash mismatch"));
    }
    debug_assert_eq!(proof.original_value_ref, proof.restored_value_ref);
    debug_assert_eq!(recomputed_ref, proof.proof_ref);
    Ok(())
}

pub(super) struct ShadowProofBuildInput<'a> {
    pub(super) namespace: &'a str,
    pub(super) key: &'a str,
    pub(super) derivation_ref: &'a str,
    pub(super) forward_recipe_ref: &'a str,
    pub(super) rollback_recipe_ref: &'a str,
    pub(super) original_schema_ref: &'a str,
    pub(super) target_schema_ref: &'a str,
    pub(super) original_value_ref: &'a str,
    pub(super) migrated_value_ref: &'a str,
    pub(super) restored_value_ref: &'a str,
    pub(super) forward_receipt_ref: &'a str,
    pub(super) rollback_receipt_ref: &'a str,
    pub(super) lazy_read_verified: bool,
}

pub(super) fn build_shadow_proof_value(input: &ShadowProofBuildInput<'_>) -> IoValue {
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
