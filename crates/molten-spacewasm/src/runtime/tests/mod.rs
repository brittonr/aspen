//! Unit tests for the Wasmtime 49 typed effect host and portable actor snapshots.

mod security;

use super::*;
use crate::guest_sdk::EffectBackend;

#[derive(Default)]
struct TestBackend {
    kv: std::collections::BTreeMap<String, Vec<u8>>,
}

impl EffectBackend for TestBackend {
    fn execute_effect(
        &mut self,
        _actor_id: &str,
        request: &crate::guest_sdk::EffectRequest,
    ) -> Result<crate::guest_sdk::EffectResponse, String> {
        match request {
            crate::guest_sdk::EffectRequest::KvRead { key } => {
                Ok(crate::guest_sdk::EffectResponse::KvValue(self.kv.get(key).cloned()))
            }
            crate::guest_sdk::EffectRequest::KvWrite { key, value } => {
                self.kv.insert(key.clone(), value.clone());
                Ok(crate::guest_sdk::EffectResponse::Ack)
            }
            crate::guest_sdk::EffectRequest::EmitTelemetry { .. }
            | crate::guest_sdk::EffectRequest::DataspaceRetract { .. }
            | crate::guest_sdk::EffectRequest::TimerSchedule { .. } => Ok(crate::guest_sdk::EffectResponse::Ack),
            crate::guest_sdk::EffectRequest::DataspaceAssert { .. } => {
                Ok(crate::guest_sdk::EffectResponse::DataspaceHandle("h1".into()))
            }
            crate::guest_sdk::EffectRequest::BlobGet { .. } => {
                Ok(crate::guest_sdk::EffectResponse::BlobBytes(Vec::new()))
            }
            crate::guest_sdk::EffectRequest::BlobPut { payload } => Ok(crate::guest_sdk::EffectResponse::BlobStored {
                content_ref: molten_preserves_shell::content_ref_from_bytes(payload),
            }),
            crate::guest_sdk::EffectRequest::Unknown { effect_id, .. } => Err(format!("unknown:{effect_id}")),
        }
    }
}

#[test]
fn portable_arch_and_snapshot_canonical_wire_roundtrip_verify_fail_closed() {
    for arch in [
        PortableArch::X86_64Linux,
        PortableArch::Aarch64Linux,
        PortableArch::Aarch64Darwin,
    ] {
        assert_eq!(PortableArch::from_tag_byte(arch.tag_byte()).unwrap(), arch);
        assert_eq!(PortableArch::from_str_strict(arch.as_str()).unwrap(), arch);
    }
    assert!(PortableArch::from_tag_byte(99).is_err());
    assert!(PortableArch::from_str_strict("mips-linux").is_err());

    let mem = vec![0x42u8; WASM_PAGE_SIZE_BYTES];
    let mem_ref = molten_preserves_shell::content_ref_from_bytes(&mem);
    let mod_ref = molten_preserves_shell::content_ref_from_bytes(b"module-bytes");
    let mut keys = std::collections::BTreeSet::new();
    keys.insert("k1".to_string());
    keys.insert("k2".to_string());
    let mut snap = PortableActorSnapshotV1 {
        schema: PORTABLE_SNAPSHOT_SCHEMA_V1.to_string(),
        actor_id: "actor-wire".into(),
        source_arch: PortableArch::X86_64Linux,
        module_blake3: mod_ref,
        linear_memory_pages: 1,
        linear_memory: mem,
        linear_memory_blake3: mem_ref,
        globals_canonical: vec![
            CanonicalGlobalEntry {
                name: "a_i32".into(),
                mutable: true,
                value: CanonicalGlobalValue::I32(-7),
            },
            CanonicalGlobalEntry {
                name: "b_f32".into(),
                mutable: false,
                value: CanonicalGlobalValue::F32Bits(3.5f32.to_bits()),
            },
        ],
        committed_seq: 4,
        idempotency_keys: keys,
        snapshot_digest: String::new(),
    };
    snap.snapshot_digest = snap.compute_digest();

    let bytes = snap.to_canonical_bytes().unwrap();
    let decoded = PortableActorSnapshotV1::from_canonical_bytes(&bytes, 16).unwrap();
    assert_eq!(decoded, snap);

    // Trailing bytes fail closed.
    let mut with_trailer = bytes.clone();
    with_trailer.push(0);
    assert!(PortableActorSnapshotV1::from_canonical_bytes(&with_trailer, 16).is_err());

    // Unsorted globals fail closed.
    let mut unsorted = snap.clone();
    unsorted.globals_canonical.reverse();
    unsorted.snapshot_digest = unsorted.compute_digest();
    assert!(unsorted.verify(None, 16).is_err());
}

#[test]
fn wasmtime_host_bridges_legacy_hostcall_namespace_through_typed_dispatcher() {
    let wasm = wat::parse_str(
        r#"
        (module
          (import "molten:hostcall" "effect-request" (func $hc (param i32 i32) (result i64)))
          (memory (export "memory") 1 2)
          (func (export "ping") (param $len i64) (result i64)
            (call $hc (i32.const 1024) (i32.wrap_i64 (local.get $len)))
          )
        )
        "#,
    )
    .unwrap();
    let mut host = WasmtimeEffectHost::new(
        super::ActorInstanceSpec {
            actor_id: "actor-hc",
            host_arch: PortableArch::X86_64Linux,
            wasm_bytes: &wasm,
            allowed_capabilities: &[crate::guest_sdk::EffectCapability::KvWrite],
            limits: WasmtimeHostLimits::default(),
        },
        TestBackend::default(),
    )
    .unwrap();
    let req = crate::guest_sdk::EffectRequest::KvWrite {
        key: "k".into(),
        value: b"v".to_vec(),
    }
    .encode_canonical()
    .unwrap();
    host.write_linear_memory(1024, &req).unwrap();
    let outcome = host
        .execute_turn_idempotent(IdempotentTurnRequest {
            command_id: "hc-1",
            export_name: "ping",
            arg: req.len() as i64,
        })
        .unwrap();
    let resp_ptr = (outcome.return_value as u64) >> 32;
    let resp_len = (outcome.return_value as u64) & 0xffff_ffff;
    assert_eq!(resp_ptr, crate::usize_to_u64(super::bindings::HOSTCALL_RESPONSE_OFFSET));
    let resp_bytes = host
        .read_linear_memory(LinearMemoryRange {
            offset_bytes: resp_ptr,
            length_bytes: resp_len,
        })
        .unwrap();
    assert_eq!(
        crate::guest_sdk::EffectResponse::decode_canonical(&resp_bytes, 65_536).unwrap(),
        crate::guest_sdk::EffectResponse::Ack
    );
    assert_eq!(host.receipts().len(), 1);
}
