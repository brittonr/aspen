use super::*;

#[derive(Default)]
struct NoopBackend;

impl EffectBackend for NoopBackend {
    fn execute_effect(
        &mut self,
        _actor_id: &str,
        _request: &crate::guest_sdk::EffectRequest,
    ) -> Result<crate::guest_sdk::EffectResponse, String> {
        Ok(crate::guest_sdk::EffectResponse::Ack)
    }
}

const V1_WAT: &str = r#"
(module
  (memory (export "memory") 1 2)
  (func (export "write_balance") (param $v i64) (result i64)
    (i64.store (i32.const 0) (local.get $v))
    (local.get $v)
  )
)
"#;

const V2_WAT: &str = r#"
(module
  (memory (export "memory") 1 2)
  (func (export "verify_rebased_balance") (param $bonus i64) (result i64)
    (local $cur i64)
    (local.set $cur (i64.load (i32.const 0)))
    (local.set $cur (i64.add (local.get $cur) (local.get $bonus)))
    (i64.store (i32.const 0) (local.get $cur))
    (local.get $cur)
  )
)
"#;

fn test_limits() -> crate::wasmtime_host::WasmtimeHostLimits {
    crate::wasmtime_host::WasmtimeHostLimits {
        max_memory_pages: 2,
        turn_fuel_budget: 100_000,
        ..crate::wasmtime_host::WasmtimeHostLimits::default()
    }
}

fn capture_live_snapshot(
    v1_wasm: &[u8],
) -> Result<crate::wasmtime_host::PortableActorSnapshotV1, Box<dyn std::error::Error>> {
    let mut active_host = crate::wasmtime_host::WasmtimeEffectHost::new(
        crate::wasmtime_host::ActorInstanceSpec {
            actor_id: "actor-live-1",
            host_arch: crate::wasmtime_host::PortableArch::X86_64Linux,
            wasm_bytes: v1_wasm,
            allowed_capabilities: &[crate::guest_sdk::EffectCapability::KvRead],
            limits: test_limits(),
        },
        NoopBackend,
    )?;
    let (bal, _) = active_host.call_export_i64("write_balance", 150)?;
    assert_eq!(bal, 150);
    Ok(active_host.snapshot()?)
}

fn run_shadow_probe(
    snapshot: &crate::wasmtime_host::PortableActorSnapshotV1,
    v2_wasm: &[u8],
    digests: (&str, &str),
    expected_return: i64,
) -> Result<ShadowWasmRebaseReceipt, ShadowRebaseError> {
    execute_shadow_wasm_rebase(
        &ShadowWasmRebaseRequest {
            shadow_actor_id: "actor-shadow-1",
            target_arch: crate::wasmtime_host::PortableArch::X86_64Linux,
            source_snapshot: snapshot,
            source_prolly_root_digest: digests.0,
            candidate_wasm_bytes: v2_wasm,
            declared_candidate_module_digest: digests.1,
            allowed_capabilities: &[crate::guest_sdk::EffectCapability::KvRead],
            limits: test_limits(),
            probe_export: "verify_rebased_balance",
            probe_arg: 25,
            expected_probe_return: expected_return,
        },
        NoopBackend,
    )
}

#[test]
// r[verify aspen.w9.shadow_live_upgrade]
fn rebases_live_actor_snapshot_into_shadow_wasm_host_and_fails_closed_on_parity_or_digest_error()
-> Result<(), Box<dyn std::error::Error>> {
    let v1_wasm = wat::parse_str(V1_WAT)?;
    let v2_wasm = wat::parse_str(V2_WAT)?;
    let v2_digest = blake3::hash(&v2_wasm).to_hex().to_string();
    let prolly_root = blake3::hash(b"prolly-root-v1").to_hex().to_string();

    let live_snapshot = capture_live_snapshot(&v1_wasm)?;
    let live_snapshot_before = live_snapshot.clone();

    let receipt = run_shadow_probe(&live_snapshot, &v2_wasm, (&prolly_root, &v2_digest), 175)?;
    assert_eq!(receipt.probe_return_value, 175);
    assert_eq!(verify_shadow_wasm_rebase_receipt(&receipt), Ok(()));
    assert_eq!(live_snapshot, live_snapshot_before);

    let parity_err = run_shadow_probe(&live_snapshot, &v2_wasm, (&prolly_root, &v2_digest), 999);
    assert_eq!(
        parity_err,
        Err(ShadowRebaseError::ParityMismatch {
            expected_return: 999,
            observed_return: 175
        })
    );
    assert_eq!(live_snapshot, live_snapshot_before);

    let bad_digest = blake3::hash(b"other-wasm").to_hex().to_string();
    let digest_err = run_shadow_probe(&live_snapshot, &v2_wasm, (&prolly_root, &bad_digest), 175);
    assert_eq!(
        digest_err,
        Err(ShadowRebaseError::CandidateModuleDigestMismatch {
            declared: bad_digest,
            actual: v2_digest
        })
    );
    Ok(())
}
