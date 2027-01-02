use molten_spacewasm::guest_sdk::EffectBackend;

pub const ACTOR_WAT: &str = r#"
(module
  (import "molten:effects" "effect-request" (func $effect_request (param i32 i32 i32 i32) (result i32)))
  (memory (export "memory") 1 4)

  (global $turn_count (export "turn_count") (mut i64) (i64.const 0))
  (global $accumulator (export "accumulator") (mut i64) (i64.const 100))
  (global $last_resp_len (export "last_resp_len") (mut i32) (i32.const 0))
  (global $f64_gauge (export "f64_gauge") (mut f64) (f64.const 1.5))
  (global $abi_version (export "abi_version") i32 (i32.const 1))

  (func (export "step_turn") (param $delta i64) (result i64)
    (local $req_len i32)
    (local $resp_len i32)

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
pub struct SharedMockBackend {
    inner: std::sync::Arc<std::sync::Mutex<SharedBackendState>>,
}

impl SharedMockBackend {
    pub(crate) fn snapshot_counts(&self) -> Result<(u64, u64, u64), String> {
        let guard = self.inner.lock().map_err(|_| "mock backend lock poisoned".to_string())?;
        Ok((guard.total_executed as u64, guard.kv.len() as u64, guard.telemetry.len() as u64))
    }
}

impl EffectBackend for SharedMockBackend {
    fn execute_effect(
        &mut self,
        _actor_id: &str,
        request: &molten_spacewasm::guest_sdk::EffectRequest,
    ) -> Result<molten_spacewasm::guest_sdk::EffectResponse, String> {
        let mut guard = self.inner.lock().map_err(|_| "mock backend lock poisoned".to_string())?;
        guard.total_executed = guard.total_executed.saturating_add(1);
        assert!(guard.total_executed > 0);
        assert!(!request.effect_id().is_empty());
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

pub fn load_effect_request(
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

pub fn allowed_caps() -> [molten_spacewasm::guest_sdk::EffectCapability; 3] {
    [
        molten_spacewasm::guest_sdk::EffectCapability::KvRead,
        molten_spacewasm::guest_sdk::EffectCapability::KvWrite,
        molten_spacewasm::guest_sdk::EffectCapability::EmitTelemetry,
    ]
}

pub(crate) fn test_limits() -> molten_spacewasm::wasmtime_host::WasmtimeHostLimits {
    molten_spacewasm::wasmtime_host::WasmtimeHostLimits {
        max_memory_pages: 2,
        max_table_elements: 128,
        max_instances: 1,
        turn_fuel_budget: 250_000,
        effect_budget: molten_spacewasm::guest_sdk::EffectBudget {
            max_fuel: 100_000,
            fuel_per_effect: 250,
            max_payload_bytes: 65_536,
            max_effects_per_turn: 64,
            max_memory_bytes: 262_144,
        },
    }
}
