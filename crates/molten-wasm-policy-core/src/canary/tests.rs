use super::*;

fn hex(label: &str) -> alloc::string::String {
    blake3::hash(label.as_bytes()).to_hex().to_string()
}

fn valid_candidate() -> ShadowWasmUpgradeCandidate {
    ShadowWasmUpgradeCandidate {
        declared_world: "molten:actor/service-v2".into(),
        declared_profile_id: "aspen-spacewasm-shadow-v1".into(),
        target_extent_digest: hex("extent-v2"),
        spacewasm_module_digest: hex("wasm-v2"),
        memory_pages: 4,
        max_memory_pages: 8,
        fuel_budget: 500_000,
        required_capabilities: alloc::vec!["kv:write".into(), "kv:read".into()],
        granted_capabilities: alloc::vec!["kv:read".into(), "kv:write".into(), "telemetry:emit".into()],
    }
}

#[test]
// r[verify aspen.w9.shadow_live_upgrade]
fn admits_valid_shadow_wasm_candidate_deterministically_and_rejects_violations() -> Result<(), ShadowWasmPolicyError> {
    let c1 = valid_candidate();
    let mut c2 = c1.clone();
    c2.required_capabilities.reverse();
    c2.granted_capabilities.reverse();

    let r1 = admit_shadow_wasm_upgrade(&c1, "aspen-spacewasm-shadow-v1")?;
    let r2 = admit_shadow_wasm_upgrade(&c2, "aspen-spacewasm-shadow-v1")?;
    assert_eq!(r1.receipt_digest, r2.receipt_digest);
    assert_eq!(r1.admitted_capabilities, alloc::vec!["kv:read".to_string(), "kv:write".to_string()]);
    assert_eq!(verify_shadow_wasm_admission(&r1), Ok(()));

    // Ungranted capability fails closed.
    let mut ungranted = c1.clone();
    ungranted.required_capabilities.push("blob:put".into());
    assert_eq!(
        admit_shadow_wasm_upgrade(&ungranted, "aspen-spacewasm-shadow-v1"),
        Err(ShadowWasmPolicyError::CapabilityNotGranted {
            capability: "blob:put".into()
        })
    );

    // Memory limit exceeded fails closed.
    let mut too_much_mem = c1.clone();
    too_much_mem.memory_pages = 9;
    assert_eq!(
        admit_shadow_wasm_upgrade(&too_much_mem, "aspen-spacewasm-shadow-v1"),
        Err(ShadowWasmPolicyError::MemoryPagesExceeded { requested: 9, limit: 8 })
    );

    // Zero fuel budget fails closed.
    let mut zero_fuel = c1.clone();
    zero_fuel.fuel_budget = 0;
    assert_eq!(
        admit_shadow_wasm_upgrade(&zero_fuel, "aspen-spacewasm-shadow-v1"),
        Err(ShadowWasmPolicyError::ZeroFuelBudget)
    );

    // Profile mismatch fails closed.
    assert_eq!(
        admit_shadow_wasm_upgrade(&c1, "different-profile"),
        Err(ShadowWasmPolicyError::ProfileMismatch {
            expected: "different-profile".into(),
            declared: "aspen-spacewasm-shadow-v1".into()
        })
    );

    // Tampered receipt fails closed.
    let mut tampered = r1;
    tampered.fuel_budget = 999_999;
    assert!(matches!(
        verify_shadow_wasm_admission(&tampered),
        Err(ShadowWasmPolicyError::ReceiptDigestMismatch { .. })
    ));
    Ok(())
}
