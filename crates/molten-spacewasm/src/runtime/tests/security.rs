//! Fail-closed wire decoding, restore, and OOB buffer security tests.

use super::super::*;
use crate::guest_sdk::EffectBackend;

struct SnapshotHeaderSpec<'a> {
    actor_id: &'a str,
    mod_ref: &'a str,
    pages: u32,
}

struct SnapshotMemSpec<'a> {
    actor_id: &'a str,
    mod_ref: &'a str,
    mem: &'a [u8],
    mem_ref: &'a str,
}

fn snapshot_wire_header(spec: SnapshotHeaderSpec<'_>) -> Vec<u8> {
    let mut buf = Vec::new();
    buf.extend_from_slice(super::super::codec::SNAPSHOT_WIRE_MAGIC);
    super::super::codec::write_len_str(&mut buf, PORTABLE_SNAPSHOT_SCHEMA_V1).unwrap();
    super::super::codec::write_len_str(&mut buf, spec.actor_id).unwrap();
    buf.push(PortableArch::X86_64Linux.tag_byte());
    super::super::codec::write_len_str(&mut buf, spec.mod_ref).unwrap();
    buf.extend_from_slice(&spec.pages.to_le_bytes());
    buf
}

fn snapshot_wire_with_mem(spec: SnapshotMemSpec<'_>) -> Vec<u8> {
    let mut buf = snapshot_wire_header(SnapshotHeaderSpec {
        actor_id: spec.actor_id,
        mod_ref: spec.mod_ref,
        pages: 1,
    });
    super::super::codec::write_len_bytes(&mut buf, spec.mem).unwrap();
    super::super::codec::write_len_str(&mut buf, spec.mem_ref).unwrap();
    buf
}

#[test]
fn b1_n1_n3_wire_decoder_rejects_oom_counts_unsorted_keys_and_non_lowercase_hex() {
    let mem = vec![0u8; WASM_PAGE_SIZE_BYTES];
    let mem_ref = molten_preserves_shell::content_ref_from_bytes(&mem);
    let mod_ref = molten_preserves_shell::content_ref_from_bytes(b"mod-b1");

    let mut crafted_globals = snapshot_wire_with_mem(SnapshotMemSpec {
        actor_id: "actor-oom",
        mod_ref: &mod_ref,
        mem: &mem,
        mem_ref: &mem_ref,
    });
    crafted_globals.extend_from_slice(&u32::MAX.to_le_bytes());
    assert!(matches!(
        PortableActorSnapshotV1::from_canonical_bytes(&crafted_globals, 4),
        Err(WasmtimeHostError::InvalidSnapshot(msg)) if msg.contains("globals count")
    ));

    let mut crafted_keys = snapshot_wire_with_mem(SnapshotMemSpec {
        actor_id: "actor-oom",
        mod_ref: &mod_ref,
        mem: &mem,
        mem_ref: &mem_ref,
    });
    crafted_keys.extend_from_slice(&0u32.to_le_bytes());
    crafted_keys.extend_from_slice(&0u64.to_le_bytes());
    crafted_keys.extend_from_slice(&u32::MAX.to_le_bytes());
    assert!(matches!(
        PortableActorSnapshotV1::from_canonical_bytes(&crafted_keys, 4),
        Err(WasmtimeHostError::InvalidSnapshot(msg)) if msg.contains("idempotency keys count")
    ));

    let bad_pages = snapshot_wire_header(SnapshotHeaderSpec {
        actor_id: "actor-oom",
        mod_ref: &mod_ref,
        pages: 99,
    });
    assert!(matches!(
        PortableActorSnapshotV1::from_canonical_bytes(&bad_pages, 4),
        Err(WasmtimeHostError::MemoryPagesExceeded {
            observed: 99,
            max_pages: 4
        })
    ));

    let mut bad_mem_len = snapshot_wire_header(SnapshotHeaderSpec {
        actor_id: "actor-oom",
        mod_ref: &mod_ref,
        pages: 1,
    });
    bad_mem_len.extend_from_slice(&128u32.to_le_bytes());
    assert!(matches!(
        PortableActorSnapshotV1::from_canonical_bytes(&bad_mem_len, 4),
        Err(WasmtimeHostError::InvalidSnapshot(msg)) if msg.contains("declared linear memory length")
    ));

    let mut unsorted_keys = snapshot_wire_with_mem(SnapshotMemSpec {
        actor_id: "actor-unsorted",
        mod_ref: &mod_ref,
        mem: &mem,
        mem_ref: &mem_ref,
    });
    unsorted_keys.extend_from_slice(&0u32.to_le_bytes());
    unsorted_keys.extend_from_slice(&0u64.to_le_bytes());
    unsorted_keys.extend_from_slice(&2u32.to_le_bytes());
    super::super::codec::write_len_str(&mut unsorted_keys, "z-key").unwrap();
    super::super::codec::write_len_str(&mut unsorted_keys, "a-key").unwrap();
    super::super::codec::write_len_str(&mut unsorted_keys, &mod_ref).unwrap();
    assert!(matches!(
        PortableActorSnapshotV1::from_canonical_bytes(&unsorted_keys, 4),
        Err(WasmtimeHostError::InvalidSnapshot(msg)) if msg.contains("strictly sorted")
    ));

    let upper_ref = format!("blake3:{}", "A".repeat(64));
    assert!(!super::super::checkpoint::is_valid_blake3_ref(&upper_ref));
    assert!(!super::super::checkpoint::is_valid_blake3_ref(&format!("blake3:{}", "g".repeat(64))));
    let mut bad_hex = PortableActorSnapshotV1 {
        schema: PORTABLE_SNAPSHOT_SCHEMA_V1.to_string(),
        actor_id: "actor-hex".into(),
        source_arch: PortableArch::X86_64Linux,
        module_blake3: upper_ref,
        linear_memory_pages: 1,
        linear_memory: mem,
        linear_memory_blake3: mem_ref,
        globals_canonical: Vec::new(),
        committed_seq: 0,
        idempotency_keys: std::collections::BTreeSet::new(),
        snapshot_digest: String::new(),
    };
    bad_hex.snapshot_digest = bad_hex.compute_digest();
    assert!(matches!(bad_hex.verify(None, 4), Err(WasmtimeHostError::InvalidSnapshot(_))));
}

#[test]
fn b2_restore_rejects_truncated_globals_canonical() {
    let wasm = wat::parse_str(
        r#"
        (module
          (memory (export "memory") 1 2)
          (global (export "counter") (mut i64) (i64.const 7))
          (global (export "version") i32 (i32.const 1))
        )
        "#,
    )
    .unwrap();
    let mut host = WasmtimeEffectHost::new(
        super::super::ActorInstanceSpec {
            actor_id: "actor-b2",
            host_arch: PortableArch::X86_64Linux,
            wasm_bytes: &wasm,
            allowed_capabilities: &[],
            limits: WasmtimeHostLimits::default(),
        },
        super::TestBackend::default(),
    )
    .unwrap();
    let mut truncated = host.snapshot().unwrap();
    assert_eq!(truncated.globals_canonical.len(), 2);
    truncated.globals_canonical.clear();
    truncated.snapshot_digest = truncated.compute_digest();

    let err = WasmtimeEffectHost::restore_from_snapshot(
        super::super::RestoreSpec {
            target_arch: PortableArch::Aarch64Linux,
            wasm_bytes: &wasm,
            snapshot: &truncated,
            allowed_capabilities: &[],
            limits: WasmtimeHostLimits::default(),
        },
        super::TestBackend::default(),
    );
    assert!(matches!(err, Err(WasmtimeHostError::GlobalRestoreFailed { .. })));
}

#[test]
fn b3_n2_oob_effect_buffers_prevent_backend_side_effects_and_oob_read_never_allocates() {
    struct CountingSink {
        calls: std::sync::Arc<std::sync::atomic::AtomicUsize>,
    }
    impl EffectBackend for CountingSink {
        fn execute_effect(
            &mut self,
            _actor_id: &str,
            _request: &crate::guest_sdk::EffectRequest,
        ) -> Result<crate::guest_sdk::EffectResponse, String> {
            self.calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            Ok(crate::guest_sdk::EffectResponse::Ack)
        }
    }

    let wasm = wat::parse_str(
        r#"
        (module
          (import "molten:effects" "effect-request" (func $eff (param i32 i32 i32 i32) (result i32)))
          (memory (export "memory") 1 1)
          ;; Calls effect-request with OOB response buffer (65500 + 256 > 65536).
          (func (export "oob_resp") (param $req_len i64) (result i64)
            (i64.extend_i32_s (call $eff (i32.const 1024) (i32.wrap_i64 (local.get $req_len)) (i32.const 65500) (i32.const 256)))
          )
          ;; Calls effect-request with OOB request buffer (65530 + req_len > 65536).
          (func (export "oob_req") (param $req_len i64) (result i64)
            (i64.extend_i32_s (call $eff (i32.const 65530) (i32.wrap_i64 (local.get $req_len)) (i32.const 4096) (i32.const 256)))
          )
        )
        "#,
    )
    .unwrap();
    let calls = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let mut host = WasmtimeEffectHost::new(
        super::super::ActorInstanceSpec {
            actor_id: "actor-b3",
            host_arch: PortableArch::X86_64Linux,
            wasm_bytes: &wasm,
            allowed_capabilities: &[crate::guest_sdk::EffectCapability::KvWrite],
            limits: WasmtimeHostLimits::default(),
        },
        CountingSink { calls: calls.clone() },
    )
    .unwrap();
    let req = crate::guest_sdk::EffectRequest::KvWrite {
        key: "k".into(),
        value: b"v".to_vec(),
    }
    .encode_canonical()
    .unwrap();
    host.write_linear_memory(1024, &req).unwrap();

    // B3: OOB response buffer must fail closed BEFORE any backend side effect executes.
    let err_resp = host.call_export_i64("oob_resp", req.len() as i64);
    assert!(matches!(
        err_resp,
        Err(WasmtimeHostError::EffectDenied(crate::guest_sdk::EffectDispatchError::MemoryExceeded { .. }))
    ));
    assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 0);

    // B3: OOB request buffer must fail closed BEFORE any backend side effect executes.
    let err_req = host.call_export_i64("oob_req", req.len() as i64);
    assert!(matches!(
        err_req,
        Err(WasmtimeHostError::EffectDenied(crate::guest_sdk::EffectDispatchError::MemoryExceeded { .. }))
    ));
    assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 0);

    // N2: Huge or OOB read_linear_memory fails closed before allocating.
    assert!(matches!(
        host.read_linear_memory(LinearMemoryRange {
            offset_bytes: 0,
            length_bytes: u64::MAX
        }),
        Err(WasmtimeHostError::MemoryOutOfBounds(_))
    ));
    assert!(matches!(
        host.read_linear_memory(LinearMemoryRange {
            offset_bytes: 65_530,
            length_bytes: 16
        }),
        Err(WasmtimeHostError::MemoryOutOfBounds(_))
    ));
}
