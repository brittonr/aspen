//! Unit tests for the Wasmtime 49 typed effect host and portable actor snapshots.

mod security;

use std::collections::BTreeMap;
use std::collections::BTreeSet;

use super::imports::HOSTCALL_RESPONSE_OFFSET;
use super::*;
use crate::guest_sdk::EffectBackend;
use crate::guest_sdk::EffectCapability;
use crate::guest_sdk::EffectRequest;
use crate::guest_sdk::EffectResponse;

#[derive(Default)]
struct TestBackend {
    kv: BTreeMap<String, Vec<u8>>,
}

impl EffectBackend for TestBackend {
    fn execute_effect(&mut self, _actor_id: &str, request: &EffectRequest) -> Result<EffectResponse, String> {
        match request {
            EffectRequest::KvRead { key } => Ok(EffectResponse::KvValue(self.kv.get(key).cloned())),
            EffectRequest::KvWrite { key, value } => {
                self.kv.insert(key.clone(), value.clone());
                Ok(EffectResponse::Ack)
            }
            EffectRequest::EmitTelemetry { .. }
            | EffectRequest::DataspaceRetract { .. }
            | EffectRequest::TimerSchedule { .. } => Ok(EffectResponse::Ack),
            EffectRequest::DataspaceAssert { .. } => Ok(EffectResponse::DataspaceHandle("h1".into())),
            EffectRequest::BlobGet { .. } => Ok(EffectResponse::BlobBytes(Vec::new())),
            EffectRequest::BlobPut { payload } => Ok(EffectResponse::BlobStored {
                content_ref: molten_preserves_shell::content_ref_from_bytes(payload),
            }),
            EffectRequest::Unknown { effect_id, .. } => Err(format!("unknown:{effect_id}")),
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
    let mut keys = BTreeSet::new();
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
            allowed_capabilities: &[EffectCapability::KvWrite],
            limits: WasmtimeHostLimits::default(),
        },
        TestBackend::default(),
    )
    .unwrap();
    let req = EffectRequest::KvWrite {
        key: "k".into(),
        value: b"v".to_vec(),
    }
    .encode_canonical()
    .unwrap();
    host.write_linear_memory(1024, &req).unwrap();
    let outcome = host.execute_turn_idempotent("hc-1", "ping", req.len() as i64).unwrap();
    let resp_ptr = (outcome.return_value as u64) >> 32;
    let resp_len = (outcome.return_value as u64) & 0xffff_ffff;
    assert_eq!(resp_ptr, crate::usize_to_u64(HOSTCALL_RESPONSE_OFFSET));
    let resp_bytes = host.read_linear_memory(resp_ptr, resp_len).unwrap();
    assert_eq!(EffectResponse::decode_canonical(&resp_bytes, 65_536).unwrap(), EffectResponse::Ack);
    assert_eq!(host.receipts().len(), 1);
}
