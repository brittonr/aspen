//! Hegel property tests for `molten.wasm.component.fabric.v1` canonical Preserves validation,
//! capability matrix admission, and unchanged-inactive `molten.wasm.component.effects.v1`.
// r[verify molten.wasm_component.admitted_fabric_effect_world]
// r[verify molten.wasm_component.official_aspen_sdk]

fn draw_preserves_leaf(tc: &hegel::TestCase) -> molten_preserves_core::model::PackedValue {
    match tc.draw(hegel::generators::integers::<u8>().min_value(0).max_value(7)) {
        0 => molten_preserves_core::model::PackedValue::Boolean(tc.draw(hegel::generators::booleans())),
        1 => molten_preserves_core::model::PackedValue::from(tc.draw(hegel::generators::integers::<u64>())),
        2 => molten_preserves_core::model::PackedValue::from(tc.draw(hegel::generators::integers::<i64>())),
        3 => molten_preserves_core::model::PackedValue::from(tc.draw(hegel::generators::integers::<u128>())),
        4 => molten_preserves_core::model::PackedValue::from(tc.draw(hegel::generators::integers::<i128>())),
        5 => molten_preserves_core::model::PackedValue::String(tc.draw(hegel::generators::text().max_size(24))),
        6 => molten_preserves_core::model::PackedValue::ByteString(tc.draw(hegel::generators::binary().max_size(24))),
        _ => molten_preserves_core::model::PackedValue::Symbol(tc.draw(hegel::generators::text().max_size(16))),
    }
}

fn draw_preserves_tree(tc: &hegel::TestCase) -> molten_preserves_core::model::PackedValue {
    let leaf_count = tc.draw(hegel::generators::integers::<usize>().min_value(1).max_value(8));
    let mut pool: Vec<_> = (0..leaf_count).map(|_| draw_preserves_leaf(tc)).collect();
    let combines = tc.draw(hegel::generators::integers::<usize>().min_value(0).max_value(4));
    for _ in 0..combines {
        let take = tc.draw(hegel::generators::integers::<usize>().min_value(0).max_value(3));
        let keep = pool.len().saturating_sub(take);
        let mut items = pool.split_off(keep);
        let node = match tc.draw(hegel::generators::integers::<u8>().min_value(0).max_value(3)) {
            0 => molten_preserves_core::build::record(&tc.draw(hegel::generators::text().max_size(12)), items),
            1 => molten_preserves_core::model::PackedValue::Sequence(items),
            2 => molten_preserves_core::model::PackedValue::Set(items.into_iter().collect()),
            _ => {
                let values = items.split_off(items.len() / 2);
                molten_preserves_core::model::PackedValue::Dictionary(items.into_iter().zip(values).collect())
            }
        };
        pool.push(node);
    }
    debug_assert!(!pool.is_empty());
    debug_assert!(leaf_count >= 1);
    molten_preserves_core::model::PackedValue::Sequence(pool)
}

#[hegel::test(test_cases = 100, derandomize = true, database = None)]
fn hegel_preserves_canonical_validation_and_non_canonical_rejection(tc: hegel::TestCase) {
    let value = draw_preserves_tree(&tc);
    let encoded = molten_preserves_core::writer::encode_canonical(&value);
    let expected_ref = molten_preserves_core::identity::ContentRef::of_value(&value).into_string();

    let validated_ref = molten_wasm_policy_core::fabric::session::replay::validate_canonical_output(
        &encoded,
        molten_wasm_policy_core::fabric::budget::Tier::ActorTurn.limits().max_single_hostcall_bytes,
    )
    .expect("canonical Preserves bytes must validate");
    assert_eq!(validated_ref, expected_ref);

    let mut trailing = encoded.clone();
    trailing.push(0x81);
    let trailing_err = molten_wasm_policy_core::fabric::session::replay::validate_canonical_output(&trailing, 65_536)
        .expect_err("trailing byte must be rejected");
    assert_eq!(trailing_err.class, molten_wasm_policy_core::fabric::DenialClass::NonCanonicalPayload);

    let mut annotated = Vec::with_capacity(encoded.len().saturating_add(2));
    annotated.push(0x85);
    annotated.push(0x81);
    annotated.extend_from_slice(&encoded);
    let ann_err = molten_wasm_policy_core::fabric::session::replay::validate_canonical_output(&annotated, 65_536)
        .expect_err("annotated Preserves payload must be rejected");
    assert_eq!(ann_err.class, molten_wasm_policy_core::fabric::DenialClass::NonCanonicalPayload);

    if encoded.len() > 1 {
        let cap = u64::try_from(encoded.len().saturating_sub(1)).expect("cap");
        let cap_err = molten_wasm_policy_core::fabric::session::replay::validate_canonical_output(&encoded, cap)
            .expect_err("payload above max_single_hostcall_bytes must be denied");
        assert_eq!(cap_err.class, molten_wasm_policy_core::fabric::DenialClass::NonCanonicalPayload);
    }
}

struct CapabilityMasks {
    grant_mask: u32,
    revoke_mask: u32,
}

fn build_masked_matrix(masks: CapabilityMasks) -> molten_wasm_policy_core::fabric::capabilities::Matrix {
    let mut matrix = molten_wasm_policy_core::fabric::capabilities::Matrix::empty();
    for (idx, operation) in molten_wasm_policy_core::fabric::Operation::ALL.iter().enumerate() {
        let bit = 1_u32 << idx;
        if (masks.grant_mask & bit) != 0 {
            let grant = molten_wasm_policy_core::fabric::capabilities::Grant {
                operation: *operation,
                resource_scope: format!("{}allowed/", operation.interface().resource_prefix()),
                policy_ref: super::support::cref("hegel-policy"),
                authority_ref: super::support::cref("hegel-authority"),
                ucan_token_ref: super::support::cref(operation.ucan_ability()),
                is_revoked: false,
            };
            matrix.grant(grant).expect("valid grant");
            if (masks.revoke_mask & bit) != 0 {
                assert!(matrix.revoke(*operation));
            }
        }
    }
    debug_assert!(molten_wasm_policy_core::fabric::Operation::ALL.len() <= 32);
    matrix
}

#[hegel::test(test_cases = 100, derandomize = true, database = None)]
fn hegel_capability_matrix_enforces_every_grant_revocation_and_scope_combination(tc: hegel::TestCase) {
    let grant_mask = tc.draw(hegel::generators::integers::<u32>().min_value(0).max_value((1_u32 << 17) - 1));
    let revoke_mask = tc.draw(hegel::generators::integers::<u32>().min_value(0).max_value((1_u32 << 17) - 1));
    let is_matching_scope = tc.draw(hegel::generators::booleans());
    let matrix = build_masked_matrix(CapabilityMasks {
        grant_mask,
        revoke_mask,
    });

    for (idx, operation) in molten_wasm_policy_core::fabric::Operation::ALL.iter().enumerate() {
        let bit = 1_u32 << idx;
        let is_granted = (grant_mask & bit) != 0;
        let is_revoked = is_granted && (revoke_mask & bit) != 0;
        let resource = if is_matching_scope {
            format!("{}allowed/item-{idx}", operation.interface().resource_prefix())
        } else {
            format!("{}forbidden/item-{idx}", operation.interface().resource_prefix())
        };
        let decision = matrix.admit(*operation, &resource);
        if !is_granted {
            assert_eq!(
                decision.expect_err("ungranted must deny").class,
                molten_wasm_policy_core::fabric::DenialClass::CapabilityNotGranted
            );
        } else if is_revoked {
            assert_eq!(
                decision.expect_err("revoked must deny").class,
                molten_wasm_policy_core::fabric::DenialClass::GrantRevoked
            );
        } else if !is_matching_scope {
            assert_eq!(
                decision.expect_err("scope mismatch must deny").class,
                molten_wasm_policy_core::fabric::DenialClass::ResourceScopeMismatch
            );
        } else {
            let admitted = decision.expect("granted unrevoked matching scope must admit");
            assert_eq!(admitted.operation, *operation);
            assert!(!admitted.is_revoked);
        }
    }
}

#[hegel::test(test_cases = 64, derandomize = true, database = None)]
fn hegel_effects_v1_stays_inactive_and_fabric_profile_rejects_wasi_or_flag_drift(tc: hegel::TestCase) {
    super::super::profile::verify_effects_v1_inactive()
        .expect("molten.wasm.component.effects.v1 must always retain execution_admitted = false");

    let mut profile = super::super::profile::supported().expect("fabric profile");
    let drift_kind = tc.draw(hegel::generators::integers::<u8>().min_value(0).max_value(4));
    match drift_kind {
        0 => profile.execution_admitted = false,
        1 => profile.allowed_wasi_interfaces.push("wasi:io/streams@0.2.6".to_string()),
        2 => profile.safety_invariants.silent_retry_permitted = true,
        3 => profile.safety_invariants.offline_replay_live_adapters = 1,
        _ => profile.safety_invariants.offline_replay_authority_grants = 1,
    }
    let expected_class = match drift_kind {
        1 => molten_wasm_policy_core::fabric::DenialClass::AmbientWasiDenied,
        _ => molten_wasm_policy_core::fabric::DenialClass::InvalidProfile,
    };
    let denial = molten_wasm_policy_core::fabric::profile::validate_runtime(&profile)
        .expect_err("drifted fabric profile must fail closed");
    assert_eq!(denial.class, expected_class);
}
