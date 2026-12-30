use molten_spacewasm::guest_sdk::EffectBackend;

const ACTOR_WAT: &str = r#"
(module
  (import "molten:effects" "effect-request" (func $effect_request (param i32 i32 i32 i32) (result i32)))
  (memory (export "memory") 1 4)

  (global $turn_count (export "turn_count") (mut i64) (i64.const 0))
  (global $accumulator (export "accumulator") (mut i64) (i64.const 100))
  (global $last_resp_len (export "last_resp_len") (mut i32) (i32.const 0))
  (global $f64_gauge (export "f64_gauge") (mut f64) (f64.const 1.5))
  (global $abi_version (export "abi_version") i32 (i32.const 1))

  ;; Offset 0: i64 accumulator (LE)
  ;; Offset 8: i64 turn_count (LE)
  ;; Offset 16: i64 last_delta (LE)
  ;; Offset 1020: i32 effect request length (0 => skip effect)
  ;; Offset 1024..2048: canonical Preserves EffectRequest bytes
  ;; Offset 4096..8192: canonical Preserves EffectResponse buffer
  (func (export "step_turn") (param $delta i64) (result i64)
    (local $req_len i32)
    (local $resp_len i32)

    ;; Execute capability-gated effect BEFORE mutating state so denied effects fail closed cleanly.
    (local.set $req_len (i32.load (i32.const 1020)))
    (if (i32.gt_s (local.get $req_len) (i32.const 0))
      (then
        (local.set $resp_len
          (call $effect_request (i32.const 1024) (local.get $req_len) (i32.const 4096) (i32.const 4096)))
        (global.set $last_resp_len (local.get $resp_len))
      )
    )

    (global.set $turn_count (i64.add (global.get $turn_count) (i64.const 1)))
    (global.set $accumulator (i64.add (global.get $accumulator) (local.get $delta)))
    (global.set $f64_gauge (f64.add (global.get $f64_gauge) (f64.const 0.25)))

    (i64.store (i32.const 0) (global.get $accumulator))
    (i64.store (i32.const 8) (global.get $turn_count))
    (i64.store (i32.const 16) (local.get $delta))

    (global.get $accumulator)
  )

  (func (export "read_turn_count") (param i64) (result i64)
    (global.get $turn_count)
  )

  (func (export "read_f64_gauge_bits") (param i64) (result i64)
    (i64.reinterpret_f64 (global.get $f64_gauge))
  )

  (func (export "infinite_loop") (param i64) (result i64)
    (loop $spin
      (br $spin)
    )
    (i64.const 0)
  )

  (func (export "grow_memory_pages") (param $pages i64) (result i64)
    (i64.extend_i32_s (memory.grow (i32.wrap_i64 (local.get $pages))))
  )
)
"#;

#[derive(Default)]
struct SharedBackendState {
    kv: std::collections::BTreeMap<String, Vec<u8>>,
    telemetry: Vec<(String, u64)>,
    total_executed: usize,
}

#[derive(Clone, Default)]
struct SharedMockBackend {
    inner: std::sync::Arc<std::sync::Mutex<SharedBackendState>>,
}

impl SharedMockBackend {
    fn snapshot_counts(&self) -> Result<(usize, usize, usize), String> {
        let guard = self.inner.lock().map_err(|_| "mock backend lock poisoned".to_string())?;
        Ok((guard.total_executed, guard.kv.len(), guard.telemetry.len()))
    }
}

impl EffectBackend for SharedMockBackend {
    fn execute_effect(
        &mut self,
        _actor_id: &str,
        request: &molten_spacewasm::guest_sdk::EffectRequest,
    ) -> Result<molten_spacewasm::guest_sdk::EffectResponse, String> {
        let mut guard = self.inner.lock().map_err(|_| "mock backend lock poisoned".to_string())?;
        guard.total_executed += 1;
        match request {
            molten_spacewasm::guest_sdk::EffectRequest::KvRead { key } => {
                Ok(molten_spacewasm::guest_sdk::EffectResponse::KvValue(guard.kv.get(key).cloned()))
            }
            molten_spacewasm::guest_sdk::EffectRequest::KvWrite { key, value } => {
                guard.kv.insert(key.clone(), value.clone());
                Ok(molten_spacewasm::guest_sdk::EffectResponse::Ack)
            }
            molten_spacewasm::guest_sdk::EffectRequest::EmitTelemetry { metric, value } => {
                guard.telemetry.push((metric.clone(), *value));
                Ok(molten_spacewasm::guest_sdk::EffectResponse::Ack)
            }
            molten_spacewasm::guest_sdk::EffectRequest::DataspaceAssert { .. } => {
                Ok(molten_spacewasm::guest_sdk::EffectResponse::DataspaceHandle("ds-live-1".into()))
            }
            molten_spacewasm::guest_sdk::EffectRequest::DataspaceRetract { .. }
            | molten_spacewasm::guest_sdk::EffectRequest::TimerSchedule { .. } => {
                Ok(molten_spacewasm::guest_sdk::EffectResponse::Ack)
            }
            molten_spacewasm::guest_sdk::EffectRequest::BlobGet { .. } => {
                Ok(molten_spacewasm::guest_sdk::EffectResponse::BlobBytes(Vec::new()))
            }
            molten_spacewasm::guest_sdk::EffectRequest::BlobPut { payload } => {
                Ok(molten_spacewasm::guest_sdk::EffectResponse::BlobStored {
                    content_ref: molten_preserves_shell::content_ref_from_bytes(payload),
                })
            }
            molten_spacewasm::guest_sdk::EffectRequest::Unknown { effect_id, .. } => {
                Err(format!("unknown:{effect_id}"))
            }
        }
    }
}

fn load_effect_request(
    host: &mut molten_spacewasm::wasmtime_host::WasmtimeEffectHost<SharedMockBackend>,
    req: &molten_spacewasm::guest_sdk::EffectRequest,
) -> Result<(), String> {
    let encoded = req.encode_canonical().map_err(|error| format!("encode effect request: {error:?}"))?;
    let encoded_len = i32::try_from(encoded.len()).map_err(|_| "encoded request exceeds i32 length".to_string())?;
    let len_le = encoded_len.to_le_bytes();
    host.write_linear_memory(1020, &len_le).map_err(|error| format!("write request length: {error}"))?;
    host.write_linear_memory(1024, &encoded).map_err(|error| format!("write request body: {error}"))?;
    Ok(())
}

#[test]
fn wasmtime_49_live_cross_isa_snapshot_restore_end_to_end_and_tamper_rejection() {
    let wasm_bytes = wat::parse_str(ACTOR_WAT).expect("valid actor WAT");
    let allowed = [
        molten_spacewasm::guest_sdk::EffectCapability::KvRead,
        molten_spacewasm::guest_sdk::EffectCapability::KvWrite,
        molten_spacewasm::guest_sdk::EffectCapability::EmitTelemetry,
    ];
    let limits = molten_spacewasm::wasmtime_host::WasmtimeHostLimits {
        max_memory_pages: 2,
        turn_fuel_budget: 250_000,
        ..molten_spacewasm::wasmtime_host::WasmtimeHostLimits::default()
    };
    let shared_backend = SharedMockBackend::default();

    // 1. Instantiate on source X86_64Linux host and execute stateful turns + capability-gated effects.
    let mut source_host = molten_spacewasm::wasmtime_host::WasmtimeEffectHost::new(
        molten_spacewasm::wasmtime_host::ActorInstanceSpec {
            actor_id: "actor-liquid-e2e",
            host_arch: molten_spacewasm::wasmtime_host::PortableArch::X86_64Linux,
            wasm_bytes: &wasm_bytes,
            allowed_capabilities: &allowed,
            limits,
        },
        shared_backend.clone(),
    )
    .expect("instantiate source wasmtime 49 host");

    load_effect_request(&mut source_host, &molten_spacewasm::guest_sdk::EffectRequest::KvWrite {
        key: "ledger/balance".into(),
        value: 110u64.to_le_bytes().to_vec(),
    })
    .expect("load kv write request");
    let turn1 = source_host.execute_turn_idempotent("cmd-1", "step_turn", 10).unwrap();
    assert_eq!(turn1.return_value, 110);
    assert!(!turn1.deduplicated);
    assert_eq!(turn1.committed_seq, 1);
    assert!(turn1.fuel_consumed > 0);

    load_effect_request(&mut source_host, &molten_spacewasm::guest_sdk::EffectRequest::EmitTelemetry {
        metric: "actor.balance".into(),
        value: 135,
    })
    .expect("load telemetry request");
    let turn2 = source_host.execute_turn_idempotent("cmd-2", "step_turn", 25).unwrap();
    assert_eq!(turn2.return_value, 135);
    assert!(!turn2.deduplicated);
    assert_eq!(turn2.committed_seq, 2);

    // Duplicate command before migration executes ZERO duplicate side effects.
    let turn2_dup = source_host.execute_turn_idempotent("cmd-2", "step_turn", 25).unwrap();
    assert!(turn2_dup.deduplicated);
    assert_eq!(turn2_dup.committed_seq, 2);
    assert_eq!(shared_backend.snapshot_counts(), Ok((2, 1, 1)));

    // Unauthorized capability (BlobPut) fails closed and emits a DeniedCapability audit receipt.
    load_effect_request(&mut source_host, &molten_spacewasm::guest_sdk::EffectRequest::BlobPut {
        payload: b"unauthorized".to_vec(),
    })
    .expect("load blob put request");
    let denied = source_host.execute_turn_idempotent("cmd-denied", "step_turn", 999);
    assert!(matches!(
        denied,
        Err(molten_spacewasm::wasmtime_host::WasmtimeHostError::EffectDenied(
            molten_spacewasm::guest_sdk::EffectDispatchError::CapabilityDenied {
                capability: molten_spacewasm::guest_sdk::EffectCapability::BlobPut,
                ..
            }
        ))
    ));
    assert_eq!(
        source_host.receipts().last().unwrap().outcome,
        molten_spacewasm::guest_sdk::EffectAuditOutcome::DeniedCapability
    );
    assert_eq!(source_host.committed_seq(), 2);

    // Strict fuel metering traps infinite loop with FuelExhausted.
    let fuel_err = source_host.call_export_i64("infinite_loop", 0);
    assert_eq!(fuel_err, Err(molten_spacewasm::wasmtime_host::WasmtimeHostError::FuelExhausted));

    // StoreLimitsBuilder enforces max_memory_pages = 2: growing by +1 succeeds, growing by +4 fails
    // (-1).
    let (grow_ok, _) = source_host.call_export_i64("grow_memory_pages", 1).unwrap();
    assert_eq!(grow_ok, 1);
    let (grow_denied, _) = source_host.call_export_i64("grow_memory_pages", 4).unwrap();
    assert_eq!(grow_denied, -1);

    // 2. Capture architecture-neutral PortableActorSnapshotV1 and canonical wire bytes.
    let snapshot = source_host.snapshot().expect("capture portable snapshot");
    assert_eq!(snapshot.source_arch, molten_spacewasm::wasmtime_host::PortableArch::X86_64Linux);
    assert_eq!(snapshot.linear_memory_pages, 2);
    assert_eq!(snapshot.committed_seq, 2);
    assert!(snapshot.idempotency_keys.contains("cmd-1"));
    assert!(snapshot.idempotency_keys.contains("cmd-2"));
    assert!(!snapshot.idempotency_keys.contains("cmd-denied"));

    let wire_bytes = snapshot.to_canonical_bytes().expect("encode canonical LE snapshot");
    let decoded_snapshot = molten_spacewasm::wasmtime_host::PortableActorSnapshotV1::from_canonical_bytes(
        &wire_bytes,
        limits.max_memory_pages,
    )
    .expect("decode canonical LE snapshot");
    assert_eq!(decoded_snapshot, snapshot);

    // 3. Tear down the first Wasmtime Engine/Store completely before cross-ISA restore.
    drop(source_host);

    // 4. Restore into a brand-new Wasmtime 49 Engine/Store tagged Aarch64Linux and measure latency.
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
    )
    .expect("restore into fresh Aarch64Linux wasmtime 49 host");
    let restore_elapsed = restore_start.elapsed();
    eprintln!(
        "wasmtime_49_cross_isa_restore_latency_ms={:.3} (micros={})",
        restore_elapsed.as_secs_f64() * 1_000.0,
        restore_elapsed.as_micros()
    );
    assert!(
        restore_elapsed.as_millis() < 500,
        "restore latency {}ms exceeded 500ms budget",
        restore_elapsed.as_millis()
    );
    assert_eq!(target_host.host_arch(), molten_spacewasm::wasmtime_host::PortableArch::Aarch64Linux);

    // Verify exact linear memory & global state continuity immediately after restore.
    let mem_header = target_host.read_linear_memory(0, 24).unwrap();
    assert_eq!(i64::from_le_bytes(mem_header[0..8].try_into().unwrap()), 135);
    assert_eq!(i64::from_le_bytes(mem_header[8..16].try_into().unwrap()), 2);
    assert_eq!(i64::from_le_bytes(mem_header[16..24].try_into().unwrap()), 25);
    assert_eq!(target_host.call_export_i64("read_turn_count", 0).unwrap().0, 2);
    assert_eq!(target_host.call_export_i64("read_f64_gauge_bits", 0).unwrap().0, 2.0f64.to_bits() as i64);

    // 5. Replaying pre-migration commands on restored Aarch64Linux host has ZERO duplicate side
    //    effects.
    let dup1 = target_host.execute_turn_idempotent("cmd-1", "step_turn", 10).unwrap();
    assert!(dup1.deduplicated);
    let dup2 = target_host.execute_turn_idempotent("cmd-2", "step_turn", 25).unwrap();
    assert!(dup2.deduplicated);
    assert_eq!(shared_backend.snapshot_counts(), Ok((2, 1, 1)));

    // Continue executing new stateful turn + capability-gated effect on restored host.
    load_effect_request(&mut target_host, &molten_spacewasm::guest_sdk::EffectRequest::EmitTelemetry {
        metric: "actor.post_migration".into(),
        value: 175,
    })
    .expect("load post-migration telemetry request");
    let turn3 = target_host.execute_turn_idempotent("cmd-3", "step_turn", 40).unwrap();
    assert_eq!(turn3.return_value, 175);
    assert!(!turn3.deduplicated);
    assert_eq!(turn3.committed_seq, 3);
    assert_eq!(target_host.call_export_i64("read_turn_count", 0).unwrap().0, 3);
    assert_eq!(target_host.call_export_i64("read_f64_gauge_bits", 0).unwrap().0, 2.25f64.to_bits() as i64);
    assert_eq!(shared_backend.snapshot_counts(), Ok((3, 1, 2)));

    // 6. Negative oracle checks: tampered snapshot bytes, memory, globals, or module digest fail
    //    closed!
    let mut tampered_mem = decoded_snapshot.clone();
    tampered_mem.linear_memory[0] ^= 0xff;
    assert!(matches!(
        molten_spacewasm::wasmtime_host::WasmtimeEffectHost::restore_from_snapshot(
            molten_spacewasm::wasmtime_host::RestoreSpec {
                target_arch: molten_spacewasm::wasmtime_host::PortableArch::Aarch64Linux,
                wasm_bytes: &wasm_bytes,
                snapshot: &tampered_mem,
                allowed_capabilities: &allowed,
                limits,
            },
            shared_backend.clone(),
        ),
        Err(molten_spacewasm::wasmtime_host::WasmtimeHostError::LinearMemoryDigestMismatch { .. })
    ));

    let mut tampered_global = decoded_snapshot.clone();
    tampered_global.committed_seq += 1;
    assert!(matches!(
        molten_spacewasm::wasmtime_host::WasmtimeEffectHost::restore_from_snapshot(
            molten_spacewasm::wasmtime_host::RestoreSpec {
                target_arch: molten_spacewasm::wasmtime_host::PortableArch::Aarch64Linux,
                wasm_bytes: &wasm_bytes,
                snapshot: &tampered_global,
                allowed_capabilities: &allowed,
                limits,
            },
            shared_backend.clone(),
        ),
        Err(molten_spacewasm::wasmtime_host::WasmtimeHostError::SnapshotDigestMismatch { .. })
    ));

    let other_wasm = wat::parse_str(r#"(module (memory (export "memory") 1))"#).unwrap();
    assert!(matches!(
        molten_spacewasm::wasmtime_host::WasmtimeEffectHost::restore_from_snapshot(
            molten_spacewasm::wasmtime_host::RestoreSpec {
                target_arch: molten_spacewasm::wasmtime_host::PortableArch::Aarch64Linux,
                wasm_bytes: &other_wasm,
                snapshot: &decoded_snapshot,
                allowed_capabilities: &allowed,
                limits,
            },
            shared_backend.clone(),
        ),
        Err(molten_spacewasm::wasmtime_host::WasmtimeHostError::ModuleDigestMismatch { .. })
    ));

    let tight_limits = molten_spacewasm::wasmtime_host::WasmtimeHostLimits {
        max_memory_pages: 1,
        ..limits
    };
    assert!(matches!(
        molten_spacewasm::wasmtime_host::WasmtimeEffectHost::restore_from_snapshot(
            molten_spacewasm::wasmtime_host::RestoreSpec {
                target_arch: molten_spacewasm::wasmtime_host::PortableArch::Aarch64Linux,
                wasm_bytes: &wasm_bytes,
                snapshot: &decoded_snapshot,
                allowed_capabilities: &allowed,
                limits: tight_limits,
            },
            shared_backend.clone(),
        ),
        Err(molten_spacewasm::wasmtime_host::WasmtimeHostError::MemoryPagesExceeded { observed: 2, limit: 1 })
    ));

    let mut tampered_wire = wire_bytes.clone();
    let mid = tampered_wire.len() / 2;
    tampered_wire[mid] ^= 0x55;
    assert!(
        molten_spacewasm::wasmtime_host::PortableActorSnapshotV1::from_canonical_bytes(
            &tampered_wire,
            limits.max_memory_pages
        )
        .is_err()
    );
}
