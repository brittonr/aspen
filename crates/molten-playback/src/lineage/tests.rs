use super::*;

fn hex_of(ch: char) -> String {
    ch.to_string().repeat(molten_preserves_core::identity::BLAKE3_HEX_LEN)
}

fn sample_derivation() -> TraceDerivationV1 {
    TraceDerivationV1::new(hex_of('1'), hex_of('2'), hex_of('3'), hex_of('4')).expect("valid sample derivation")
}

// r[verify derive.aspen.trace_drv]
#[test]
fn derivation_encoding_is_deterministic_and_matches_mantle_golden_drv_id() {
    fn ref_part(hasher: &mut blake3::Hasher, value: &[u8]) {
        let len = u64::try_from(value.len()).unwrap_or(u64::MAX);
        hasher.update(&len.to_le_bytes());
        hasher.update(value);
    }
    fn ref_field(hasher: &mut blake3::Hasher, label: &str, value: &[u8]) {
        ref_part(hasher, label.as_bytes());
        ref_part(hasher, value);
    }

    let drv_a = sample_derivation();
    let drv_b = sample_derivation();
    assert_eq!(drv_a, drv_b);
    assert!(drv_a.validate().is_ok());
    assert_eq!(drv_a.schema_version, COMMIT_DERIVATION_SCHEMA_V1);
    assert_eq!(drv_a.mode, "hermetic_recipe");
    assert_eq!(drv_a.parent_tree_ids, vec![hex_of('1')]);

    // Independent golden verification against mantle.vcs.commit-derivation.v1 framing.
    let mut hasher = blake3::Hasher::new();
    hasher.update(b"mantle.vcs.commit-derivation.v1");
    ref_field(&mut hasher, "schema_version", b"mantle.vcs.commit-derivation.v1");
    ref_field(&mut hasher, "parent_tree_id_count", &1u64.to_le_bytes());
    ref_field(&mut hasher, "parent_tree_id", drv_a.initial_state_hash.as_bytes());
    ref_field(&mut hasher, "mode", b"hermetic_recipe");
    ref_field(&mut hasher, "recipe_digest", drv_a.recipe_digest.as_bytes());
    ref_field(&mut hasher, "tool_closure_digest", drv_a.tool_closure_digest.as_bytes());
    ref_field(&mut hasher, "has_fod_provenance", &[0]);
    let expected_id = hasher.finalize().to_hex().to_string();
    assert_eq!(drv_a.derivation_id, expected_id);

    let wire_json = drv_a.to_mantle_wire_json().expect("wire json");
    assert!(wire_json.contains("\"schema_version\":\"mantle.vcs.commit-derivation.v1\""));
    assert!(wire_json.contains("\"mode\":\"hermetic_recipe\""));
    assert!(wire_json.contains(&drv_a.recipe_digest));
    assert!(wire_json.contains(&drv_a.tool_closure_digest));
}

// r[verify derive.aspen.trace_drv]
#[test]
fn policy_rebase_changes_derivation_id_while_pinning_state_and_effect_log() {
    let drv_v1 = sample_derivation();
    let drv_v2 = drv_v1.rebased_policy(hex_of('9')).expect("rebased policy");

    assert_eq!(drv_v1.initial_state_hash, drv_v2.initial_state_hash);
    assert_eq!(drv_v1.handler_profile_hash, drv_v2.handler_profile_hash);
    assert_eq!(drv_v1.effect_log_hash, drv_v2.effect_log_hash);
    assert_eq!(drv_v1.tool_closure_digest, drv_v2.tool_closure_digest);
    assert_ne!(drv_v1.policy_tree_hash, drv_v2.policy_tree_hash);
    assert_ne!(drv_v1.recipe_digest, drv_v2.recipe_digest);
    assert_ne!(drv_v1.derivation_id, drv_v2.derivation_id);
    assert!(drv_v2.validate().is_ok());
}

// r[verify derive.aspen.trace_drv]
#[test]
fn preserves_round_trip_and_content_ref_constructor_succeed() {
    let drv = TraceDerivationV1::from_content_refs(&TraceContentRefs {
        initial_state_ref: &format!("blake3:{}", hex_of('a')),
        policy_tree_ref: &format!("blake3:{}", hex_of('b')),
        handler_profile_ref: &format!("blake3:{}", hex_of('c')),
        effect_log_ref: &format!("blake3:{}", hex_of('d')),
    })
    .expect("from_content_refs");

    let encoded = drv.to_preserves();
    let decoded = TraceDerivationV1::from_preserves(&encoded).expect("decode preserves");
    assert_eq!(drv, decoded);
}

// r[verify derive.aspen.trace_drv]
#[test]
fn tamper_rejection_fails_closed_on_any_mutated_field() {
    let base = sample_derivation();

    let mut bad_drv_id = base.clone();
    bad_drv_id.derivation_id = hex_of('f');
    assert!(matches!(bad_drv_id.validate(), Err(TraceDerivationError::DerivationIdMismatch { .. })));

    let mut bad_policy = base.clone();
    bad_policy.policy_tree_hash = hex_of('e');
    assert!(matches!(bad_policy.validate(), Err(TraceDerivationError::RecipeDigestMismatch { .. })));

    let mut bad_effect = base.clone();
    bad_effect.effect_log_hash = hex_of('d');
    assert!(matches!(bad_effect.validate(), Err(TraceDerivationError::RecipeDigestMismatch { .. })));

    let mut bad_handler = base.clone();
    bad_handler.handler_profile_hash = hex_of('c');
    assert!(matches!(bad_handler.validate(), Err(TraceDerivationError::RecipeDigestMismatch { .. })));

    let mut bad_tool_closure = base.clone();
    bad_tool_closure.tool_closure_digest = hex_of('b');
    assert!(matches!(bad_tool_closure.validate(), Err(TraceDerivationError::ToolClosureDigestMismatch { .. })));

    let mut bad_schema = base.clone();
    bad_schema.schema_version = "mantle.vcs.commit-derivation.v2".to_string();
    assert!(matches!(bad_schema.validate(), Err(TraceDerivationError::UnsupportedSchemaVersion { .. })));

    // Uppercase hex rejected fail-closed.
    let upper_err = TraceDerivationV1::new(hex_of('A'), hex_of('2'), hex_of('3'), hex_of('4'));
    assert!(matches!(upper_err, Err(TraceDerivationError::InvalidDigest { .. })));

    // Unsorted and duplicate parent_tree_ids rejected fail-closed.
    let unsorted = TraceDerivationV1::with_parent_tree_ids(
        vec![hex_of('b'), hex_of('a')],
        hex_of('1'),
        hex_of('2'),
        hex_of('3'),
        hex_of('4'),
    );
    assert_eq!(unsorted, Err(TraceDerivationError::UnsortedParentTreeIds));

    let duplicate = TraceDerivationV1::with_parent_tree_ids(
        vec![hex_of('a'), hex_of('a')],
        hex_of('1'),
        hex_of('2'),
        hex_of('3'),
        hex_of('4'),
    );
    assert!(matches!(duplicate, Err(TraceDerivationError::DuplicateParentTreeId { .. })));
}
