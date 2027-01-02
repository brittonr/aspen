use crate::harness::*;

fn run_source_phase(
    wasm_bytes: &[u8],
    shared_backend: &SharedMockBackend,
) -> Result<(molten_spacewasm::wasmtime_host::PortableActorSnapshotV1, Vec<u8>), Box<dyn std::error::Error>> {
    let allowed = allowed_caps();
    let limits = test_limits();
    let mut source_host = molten_spacewasm::wasmtime_host::WasmtimeEffectHost::new(
        molten_spacewasm::wasmtime_host::ActorInstanceSpec {
            actor_id: "actor-liquid-e2e",
            host_arch: molten_spacewasm::wasmtime_host::PortableArch::X86_64Linux,
            wasm_bytes,
            allowed_capabilities: &allowed,
            limits,
        },
        shared_backend.clone(),
    )?;

    load_effect_request(&mut source_host, &molten_spacewasm::guest_sdk::EffectRequest::KvWrite {
        key: "ledger/balance".into(),
        value: 110u64.to_le_bytes().to_vec(),
    })?;
    let turn1 = source_host.execute_turn_idempotent(molten_spacewasm::wasmtime_host::IdempotentTurnRequest {
        command_id: "cmd-1",
        export_name: "step_turn",
        arg: 10,
    })?;
    assert_eq!(turn1.return_value, 110);
    assert!(!turn1.deduplicated);
    assert_eq!(turn1.committed_seq, 1);
    assert!(turn1.fuel_consumed > 0);

    load_effect_request(&mut source_host, &molten_spacewasm::guest_sdk::EffectRequest::EmitTelemetry {
        metric: "actor.balance".into(),
        value: 135,
    })?;
    let turn2 = source_host.execute_turn_idempotent(molten_spacewasm::wasmtime_host::IdempotentTurnRequest {
        command_id: "cmd-2",
        export_name: "step_turn",
        arg: 25,
    })?;
    assert_eq!(turn2.return_value, 135);
    assert!(!turn2.deduplicated);
    assert_eq!(turn2.committed_seq, 2);

    let turn2_dup = source_host.execute_turn_idempotent(molten_spacewasm::wasmtime_host::IdempotentTurnRequest {
        command_id: "cmd-2",
        export_name: "step_turn",
        arg: 25,
    })?;
    assert!(turn2_dup.deduplicated);
    assert_eq!(turn2_dup.committed_seq, 2);
    assert_eq!(shared_backend.snapshot_counts(), Ok((2, 1, 1)));

    verify_source_guards(&mut source_host)?;
    let snapshot = source_host.snapshot()?;
    assert_eq!(snapshot.source_arch, molten_spacewasm::wasmtime_host::PortableArch::X86_64Linux);
    assert_eq!(snapshot.linear_memory_pages, 2);
    assert_eq!(snapshot.committed_seq, 2);
    assert!(snapshot.idempotency_keys.contains("cmd-1"));
    assert!(snapshot.idempotency_keys.contains("cmd-2"));
    assert!(!snapshot.idempotency_keys.contains("cmd-denied"));

    let wire_bytes = snapshot.to_canonical_bytes()?;
    let decoded = molten_spacewasm::wasmtime_host::PortableActorSnapshotV1::from_canonical_bytes(
        &wire_bytes,
        limits.max_memory_pages,
    )?;
    assert_eq!(decoded, snapshot);
    Ok((decoded, wire_bytes))
}

fn verify_source_guards(
    source_host: &mut molten_spacewasm::wasmtime_host::WasmtimeEffectHost<SharedMockBackend>,
) -> Result<(), Box<dyn std::error::Error>> {
    load_effect_request(source_host, &molten_spacewasm::guest_sdk::EffectRequest::BlobPut {
        payload: b"unauthorized".to_vec(),
    })?;
    let denied = source_host.execute_turn_idempotent(molten_spacewasm::wasmtime_host::IdempotentTurnRequest {
        command_id: "cmd-denied",
        export_name: "step_turn",
        arg: 999,
    });
    assert!(matches!(
        denied,
        Err(molten_spacewasm::wasmtime_host::WasmtimeHostError::EffectDenied(
            molten_spacewasm::guest_sdk::EffectDispatchError::CapabilityDenied {
                capability: molten_spacewasm::guest_sdk::EffectCapability::BlobPut,
                ..
            }
        ))
    ));
    let last_receipt = source_host.receipts().last().ok_or("missing audit receipt")?;
    assert_eq!(last_receipt.outcome, molten_spacewasm::guest_sdk::EffectAuditOutcome::DeniedCapability);
    assert_eq!(source_host.committed_seq(), 2);

    let fuel_err = source_host.call_export_i64("infinite_loop", 0);
    assert_eq!(fuel_err, Err(molten_spacewasm::wasmtime_host::WasmtimeHostError::FuelExhausted));

    let (grow_ok, _) = source_host.call_export_i64("grow_memory_pages", 1)?;
    assert_eq!(grow_ok, 1);
    let (grow_denied, _) = source_host.call_export_i64("grow_memory_pages", 4)?;
    assert_eq!(grow_denied, -1);
    Ok(())
}

fn verify_restored_host(
    target_host: &mut molten_spacewasm::wasmtime_host::WasmtimeEffectHost<SharedMockBackend>,
    shared_backend: &SharedMockBackend,
) -> Result<(), Box<dyn std::error::Error>> {
    assert_eq!(target_host.host_arch(), molten_spacewasm::wasmtime_host::PortableArch::Aarch64Linux);

    let mem_header = target_host.read_linear_memory(molten_spacewasm::wasmtime_host::LinearMemoryRange {
        offset_bytes: 0,
        length_bytes: 24,
    })?;
    assert_eq!(i64::from_le_bytes(mem_header[0..8].try_into()?), 135);
    assert_eq!(i64::from_le_bytes(mem_header[8..16].try_into()?), 2);
    assert_eq!(i64::from_le_bytes(mem_header[16..24].try_into()?), 25);
    assert_eq!(target_host.call_export_i64("read_turn_count", 0)?.0, 2);
    assert_eq!(target_host.call_export_i64("read_f64_gauge_bits", 0)?.0, 2.0f64.to_bits() as i64);

    assert!(
        target_host
            .execute_turn_idempotent(molten_spacewasm::wasmtime_host::IdempotentTurnRequest {
                command_id: "cmd-1",
                export_name: "step_turn",
                arg: 10,
            })?
            .deduplicated
    );
    assert!(
        target_host
            .execute_turn_idempotent(molten_spacewasm::wasmtime_host::IdempotentTurnRequest {
                command_id: "cmd-2",
                export_name: "step_turn",
                arg: 25,
            })?
            .deduplicated
    );
    assert_eq!(shared_backend.snapshot_counts(), Ok((2, 1, 1)));

    load_effect_request(target_host, &molten_spacewasm::guest_sdk::EffectRequest::EmitTelemetry {
        metric: "actor.post_migration".into(),
        value: 175,
    })?;
    let turn3 = target_host.execute_turn_idempotent(molten_spacewasm::wasmtime_host::IdempotentTurnRequest {
        command_id: "cmd-3",
        export_name: "step_turn",
        arg: 40,
    })?;
    assert_eq!(turn3.return_value, 175);
    assert!(!turn3.deduplicated);
    assert_eq!(turn3.committed_seq, 3);
    assert_eq!(target_host.call_export_i64("read_turn_count", 0)?.0, 3);
    assert_eq!(target_host.call_export_i64("read_f64_gauge_bits", 0)?.0, 2.25f64.to_bits() as i64);
    assert_eq!(shared_backend.snapshot_counts(), Ok((3, 1, 2)));
    Ok(())
}

fn verify_tamper_rejection(
    wasm_bytes: &[u8],
    decoded_snapshot: &molten_spacewasm::wasmtime_host::PortableActorSnapshotV1,
    wire_bytes: &[u8],
    shared_backend: &SharedMockBackend,
) -> Result<(), Box<dyn std::error::Error>> {
    let allowed = allowed_caps();
    let limits = test_limits();
    let restore = |wasm: &[u8], snap: &molten_spacewasm::wasmtime_host::PortableActorSnapshotV1, lim| {
        molten_spacewasm::wasmtime_host::WasmtimeEffectHost::restore_from_snapshot(
            molten_spacewasm::wasmtime_host::RestoreSpec {
                target_arch: molten_spacewasm::wasmtime_host::PortableArch::Aarch64Linux,
                wasm_bytes: wasm,
                snapshot: snap,
                allowed_capabilities: &allowed,
                limits: lim,
            },
            shared_backend.clone(),
        )
    };

    let mut tampered_mem = decoded_snapshot.clone();
    tampered_mem.linear_memory[0] ^= 0xff;
    assert!(matches!(
        restore(wasm_bytes, &tampered_mem, limits),
        Err(molten_spacewasm::wasmtime_host::WasmtimeHostError::LinearMemoryDigestMismatch { .. })
    ));

    let mut tampered_global = decoded_snapshot.clone();
    tampered_global.committed_seq = tampered_global.committed_seq.saturating_add(1);
    assert!(matches!(
        restore(wasm_bytes, &tampered_global, limits),
        Err(molten_spacewasm::wasmtime_host::WasmtimeHostError::SnapshotDigestMismatch { .. })
    ));

    let other_wasm = wat::parse_str(r#"(module (memory (export "memory") 1))"#)?;
    assert!(matches!(
        restore(&other_wasm, decoded_snapshot, limits),
        Err(molten_spacewasm::wasmtime_host::WasmtimeHostError::ModuleDigestMismatch { .. })
    ));

    let tight_limits = molten_spacewasm::wasmtime_host::WasmtimeHostLimits {
        max_memory_pages: 1,
        ..limits
    };
    assert!(matches!(
        restore(wasm_bytes, decoded_snapshot, tight_limits),
        Err(molten_spacewasm::wasmtime_host::WasmtimeHostError::MemoryPagesExceeded {
            observed: 2,
            max_pages: 1
        })
    ));

    let mut tampered_wire = wire_bytes.to_vec();
    let mid = tampered_wire.len() / 2;
    tampered_wire[mid] ^= 0x55;
    assert!(
        molten_spacewasm::wasmtime_host::PortableActorSnapshotV1::from_canonical_bytes(
            &tampered_wire,
            limits.max_memory_pages
        )
        .is_err()
    );
    Ok(())
}

#[test]
fn wasmtime_49_live_cross_isa_snapshot_restore_end_to_end_and_tamper_rejection()
-> Result<(), Box<dyn std::error::Error>> {
    let wasm_bytes = wat::parse_str(ACTOR_WAT)?;
    let shared_backend = SharedMockBackend::default();
    let (decoded_snapshot, wire_bytes) = run_source_phase(&wasm_bytes, &shared_backend)?;
    let allowed = allowed_caps();
    let limits = test_limits();
    let restore_start = std::time::Instant::now();
    let mut target_host = molten_spacewasm::wasmtime_host::WasmtimeEffectHost::restore_from_snapshot(
        molten_spacewasm::wasmtime_host::RestoreSpec {
            target_arch: molten_spacewasm::wasmtime_host::PortableArch::Aarch64Linux,
            wasm_bytes: &wasm_bytes,
            snapshot: &decoded_snapshot,
            allowed_capabilities: &allowed,
            limits,
        },
        shared_backend.clone(),
    )?;
    let restore_elapsed = restore_start.elapsed();
    assert!(
        restore_elapsed.as_millis() < 500,
        "restore latency {}ms exceeded 500ms budget",
        restore_elapsed.as_millis()
    );
    verify_restored_host(&mut target_host, &shared_backend)?;
    verify_tamper_rejection(&wasm_bytes, &decoded_snapshot, &wire_bytes, &shared_backend)?;
    Ok(())
}
