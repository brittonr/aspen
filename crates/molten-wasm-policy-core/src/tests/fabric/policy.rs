//! Capability-matrix, import-surface, cumulative budget, canonical output, and profile checks
//! for `molten.wasm.component.fabric.v1` (`aspen:fabric@1.0.0`).
// r[verify molten.wasm_component.admitted_fabric_effect_world]

use alloc::string::ToString;

fn sample_ref(seed: &str) -> alloc::string::String {
    crate::refs::content_ref(seed.as_bytes())
}

fn canonical_bytes(label: &str) -> alloc::vec::Vec<u8> {
    let value = molten_preserves_core::build::record(label, alloc::vec![molten_preserves_core::build::string("ok")]);
    molten_preserves_core::writer::encode_canonical(&value)
}

pub(super) fn grant_for(operation: crate::fabric::Operation) -> crate::fabric::capabilities::Grant {
    crate::fabric::capabilities::Grant {
        operation,
        resource_scope: alloc::string::String::from(operation.interface().resource_prefix()),
        policy_ref: sample_ref("policy"),
        authority_ref: sample_ref("authority"),
        ucan_token_ref: sample_ref("ucan-token"),
        is_revoked: false,
    }
}

pub(super) fn full_matrix() -> crate::fabric::capabilities::Matrix {
    let mut matrix = crate::fabric::capabilities::Matrix::empty();
    for operation in crate::fabric::Operation::ALL {
        matrix.grant(grant_for(operation)).expect("valid grant");
    }
    matrix
}

// r[verify molten.wasm_component.admitted_fabric_effect_world]
#[test]
fn capability_matrix_checks_every_operation_grant_revocation_and_scope() {
    let empty = crate::fabric::capabilities::Matrix::empty();
    for operation in crate::fabric::Operation::ALL {
        let resource = alloc::format!("{}item-1", operation.interface().resource_prefix());
        let err = empty.admit(operation, &resource).expect_err("empty matrix denies every op");
        assert_eq!(err.class, crate::fabric::DenialClass::CapabilityNotGranted);
        assert_eq!(crate::fabric::Operation::parse_effect_id(operation.effect_id()), Some(operation));
    }

    let mut matrix = full_matrix();
    assert_eq!(matrix.grant_count(), 17);
    for operation in crate::fabric::Operation::ALL {
        let valid_resource = alloc::format!("{}item-1", operation.interface().resource_prefix());
        matrix.admit(operation, &valid_resource).expect("granted op admits scoped resource");

        let bare = operation.interface().resource_prefix();
        assert_eq!(
            matrix.admit(operation, bare).expect_err("bare prefix denied").class,
            crate::fabric::DenialClass::ResourceScopeMismatch
        );
        assert_eq!(
            matrix.admit(operation, "molten://other/item-1").expect_err("wrong iface denied").class,
            crate::fabric::DenialClass::ResourceScopeMismatch
        );
        assert!(matrix.revoke(operation));
        assert_eq!(
            matrix.admit(operation, &valid_resource).expect_err("revoked denied").class,
            crate::fabric::DenialClass::GrantRevoked
        );
    }

    let mut bad_ref_grant = grant_for(crate::fabric::Operation::BlobGet);
    bad_ref_grant.policy_ref = "not-a-blake3-ref".to_string();
    let err = crate::fabric::capabilities::Matrix::empty().grant(bad_ref_grant).expect_err("bad ref denied");
    assert_eq!(err.class, crate::fabric::DenialClass::InvalidEvidenceRef);
}

// r[verify molten.wasm_component.admitted_fabric_effect_world]
#[test]
fn import_validation_admits_closed_world_and_denies_wasi_or_unknown() {
    let admitted = crate::fabric::ALLOWED_IMPORTS.iter().map(|s| (*s).to_string()).collect::<alloc::vec::Vec<_>>();
    crate::fabric::capabilities::validate_imports(&admitted).expect("closed 6-interface set admitted");

    let wasi = alloc::vec!["wasi:clocks/wall-clock@0.2.6".to_string()];
    assert_eq!(
        crate::fabric::capabilities::validate_imports(&wasi).expect_err("ambient WASI denied").class,
        crate::fabric::DenialClass::AmbientWasiDenied
    );

    let unknown = alloc::vec!["aspen:fabric/shell-exec@1.0.0".to_string()];
    assert_eq!(
        crate::fabric::capabilities::validate_imports(&unknown).expect_err("undeclared import denied").class,
        crate::fabric::DenialClass::UndeclaredImport
    );

    let unsorted = alloc::vec![
        "aspen:fabric/time@1.0.0".to_string(),
        "aspen:fabric/actor@1.0.0".to_string(),
    ];
    assert_eq!(
        crate::fabric::capabilities::validate_imports(&unsorted).expect_err("unsorted imports denied").class,
        crate::fabric::DenialClass::InvalidImportSurface
    );
}

// r[verify molten.wasm_component.admitted_fabric_effect_world]
#[test]
fn cumulative_budgets_enforce_fuel_memory_bytes_calls_and_host_deadline() {
    let limits = crate::fabric::budget::Limits {
        max_fuel: 1_000,
        max_memory_bytes: 4_096,
        max_single_hostcall_bytes: 512,
        max_cumulative_hostcall_bytes: 1_000,
        max_hostcalls_per_turn: 2,
        epoch_deadline_ticks: 100,
        epoch_tick_interval_ms: 1,
        host_future_deadline_ms: 500,
        host_cleanup_deadline_ms: 100,
    };
    let mut ledger = crate::fabric::budget::Ledger::new(limits).expect("valid limits");

    assert_eq!(
        ledger
            .commit_outbound_hostcall(crate::fabric::budget::HostcallCharge {
                fuel_units: 100,
                payload_bytes: 513,
            })
            .expect_err("single call cap")
            .class,
        crate::fabric::DenialClass::HostcallByteBudgetExceeded
    );
    assert_eq!(ledger.hostcalls_used(), 0);
    assert_eq!(ledger.fuel_spent(), 0);

    assert_eq!(
        ledger.validate_host_deadline_ms(0).expect_err("zero deadline").class,
        crate::fabric::DenialClass::HostDeadlineExceeded
    );
    assert_eq!(
        ledger.validate_host_deadline_ms(501).expect_err("over-cap deadline").class,
        crate::fabric::DenialClass::HostDeadlineExceeded
    );
    assert_eq!(ledger.validate_host_deadline_ms(500).expect("within cap"), 500);

    ledger.reserve_memory_bytes(3_000).expect("within memory cap");
    assert_eq!(
        ledger.reserve_memory_bytes(1_097).expect_err("exceeds memory cap").class,
        crate::fabric::DenialClass::MemoryBudgetExceeded
    );
    assert_eq!(ledger.memory_used_bytes(), 3_000);

    ledger
        .commit_outbound_hostcall(crate::fabric::budget::HostcallCharge {
            fuel_units: 400,
            payload_bytes: 500,
        })
        .expect("call 1");
    ledger
        .commit_outbound_hostcall(crate::fabric::budget::HostcallCharge {
            fuel_units: 400,
            payload_bytes: 500,
        })
        .expect("call 2");
    assert_eq!(ledger.cumulative_hostcall_bytes(), 1_000);
    assert_eq!(ledger.hostcalls_used(), 2);
    assert_eq!(
        ledger
            .commit_outbound_hostcall(crate::fabric::budget::HostcallCharge {
                fuel_units: 100,
                payload_bytes: 1,
            })
            .expect_err("exceeds cumulative bytes")
            .class,
        crate::fabric::DenialClass::HostcallByteBudgetExceeded
    );
    assert_eq!(
        ledger
            .commit_outbound_hostcall(crate::fabric::budget::HostcallCharge {
                fuel_units: 100,
                payload_bytes: 0,
            })
            .expect_err("exceeds call count")
            .class,
        crate::fabric::DenialClass::HostcallCountExceeded
    );
    assert_eq!(ledger.charge_fuel(201).expect_err("exceeds fuel").class, crate::fabric::DenialClass::FuelExhausted);
}

// r[verify molten.wasm_component.admitted_fabric_effect_world]
#[test]
fn rejects_non_canonical_guest_output_and_verifies_generated_profiles() {
    let valid = canonical_bytes("guest-output");
    let valid_ref =
        crate::fabric::session::replay::validate_canonical_output(&valid, 65_536).expect("canonical output passes");
    assert_eq!(valid_ref, crate::refs::content_ref(&valid));

    let mut trailing = valid.clone();
    trailing.push(0x80);
    assert_eq!(
        crate::fabric::session::replay::validate_canonical_output(&trailing, 65_536)
            .expect_err("trailing byte denied")
            .class,
        crate::fabric::DenialClass::NonCanonicalPayload
    );

    let mut annotated = alloc::vec![0x85, 0x80];
    annotated.extend_from_slice(&valid);
    assert_eq!(
        crate::fabric::session::replay::validate_canonical_output(&annotated, 65_536)
            .expect_err("annotation denied")
            .class,
        crate::fabric::DenialClass::NonCanonicalPayload
    );

    let mut over_depth = alloc::vec![0xB5; 40];
    over_depth.extend(alloc::vec![0x84; 40]);
    assert_eq!(
        crate::fabric::session::replay::validate_canonical_output(&over_depth, 65_536)
            .expect_err("over-depth denied")
            .class,
        crate::fabric::DenialClass::NonCanonicalPayload
    );

    let fabric_json = include_str!("../../../../../config/wasm-component-runtime/generated/fabric-profile.json");
    let exported: crate::fabric::profile::Export =
        serde_json::from_str(fabric_json).expect("fabric-profile.json decodes");
    crate::fabric::profile::validate_export(&exported).expect("fabric-profile.json satisfies pure policy");

    let effects_json = include_str!("../../../../../config/wasm-component-runtime/generated/effect-contract.json");
    let snapshot: crate::fabric::profile::EffectsV1Snapshot =
        serde_json::from_str(effects_json).expect("effect-contract.json decodes");
    crate::fabric::profile::validate_effects_v1_inactive(&snapshot).expect("effects.v1 stays execution_admitted=false");
}
