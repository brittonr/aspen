//! Wasmtime 49 host runtime with fuel metering, memory bounds, and idempotent turn execution.

use crate::guest_sdk::EffectBackend;

pub(super) struct HostStoreData<B: EffectBackend> {
    pub(super) limits: wasmtime::StoreLimits,
    pub(super) dispatcher: crate::guest_sdk::TypedEffectDispatcher<B>,
    pub(super) last_effect_error: Option<crate::guest_sdk::EffectDispatchError>,
}

/// Real Wasmtime 49 host executing compiled Wasm modules with strict fuel metering
/// (`consume_fuel(true)`), [`wasmtime::StoreLimitsBuilder`] memory/table bounds,
/// capability-gated [`TypedEffectDispatcher`] bridging (`molten.wasm.component.effects.v1`),
/// and portable cross-ISA [`super::PortableActorSnapshotV1`] capture/restore.
pub struct WasmtimeEffectHost<B: EffectBackend + 'static> {
    pub(super) actor_id: String,
    pub(super) host_arch: super::PortableArch,
    pub(super) module_blake3: String,
    pub(super) limits: super::WasmtimeHostLimits,
    pub(super) _engine: wasmtime::Engine,
    pub(super) module: wasmtime::Module,
    pub(super) store: wasmtime::Store<HostStoreData<B>>,
    pub(super) instance: wasmtime::Instance,
    pub(super) committed_seq: u64,
    pub(super) idempotency_keys: std::collections::BTreeSet<String>,
}

/// Explicit actor instantiation specification for [`WasmtimeEffectHost::new`].
#[derive(Clone, Copy, Debug)]
pub struct ActorInstanceSpec<'a> {
    pub actor_id: &'a str,
    pub host_arch: super::PortableArch,
    pub wasm_bytes: &'a [u8],
    pub allowed_capabilities: &'a [crate::guest_sdk::EffectCapability],
    pub limits: super::WasmtimeHostLimits,
}

/// Command identity, export name, and argument for an idempotent guest turn invocation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IdempotentTurnRequest<'a> {
    pub command_id: &'a str,
    pub export_name: &'a str,
    pub arg: i64,
}

/// Byte offset and length for a bounded read from guest linear memory.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LinearMemoryRange {
    pub offset_bytes: u64,
    pub length_bytes: u64,
}

fn compile_canonical_module(
    wasm_bytes: &[u8],
) -> Result<(wasmtime::Engine, wasmtime::Module), super::WasmtimeHostError> {
    let mut config = wasmtime::Config::new();
    config.consume_fuel(true);
    // Canonicalize NaN bit patterns for bit-exact cross-ISA (x86_64 <-> aarch64) parity.
    config.cranelift_nan_canonicalization(true);
    let engine =
        wasmtime::Engine::new(&config).map_err(|e| super::WasmtimeHostError::CompilationFailed(e.to_string()))?;
    let module = wasmtime::Module::from_binary(&engine, wasm_bytes)
        .map_err(|e| super::WasmtimeHostError::CompilationFailed(e.to_string()))?;
    Ok((engine, module))
}

impl<B: EffectBackend + 'static> WasmtimeEffectHost<B> {
    /// Compiles and instantiates a real Wasm module on a fresh Wasmtime 49 [`wasmtime::Engine`]
    /// and [`wasmtime::Store`] with fuel metering, memory bounds, and typed effect host imports.
    pub fn new(spec: ActorInstanceSpec<'_>, backend: B) -> Result<Self, super::WasmtimeHostError> {
        let ActorInstanceSpec {
            actor_id,
            host_arch,
            wasm_bytes,
            allowed_capabilities,
            limits,
        } = spec;
        let actor_id = actor_id.to_owned();
        if actor_id.is_empty() {
            return Err(super::WasmtimeHostError::InvalidLimits("actor_id must not be empty".into()));
        }
        limits.validate()?;
        let max_memory_bytes = limits.max_memory_bytes()?;
        let module_blake3 = molten_preserves_shell::content_ref_from_bytes(wasm_bytes);
        let (engine, module) = compile_canonical_module(wasm_bytes)?;

        let store_limits = wasmtime::StoreLimitsBuilder::new()
            .memory_size(max_memory_bytes)
            .table_elements(limits.max_table_elements)
            .instances(limits.max_instances)
            .memories(1)
            .tables(1)
            .build();
        let dispatcher = crate::guest_sdk::TypedEffectDispatcher::new(
            actor_id.clone(),
            0,
            allowed_capabilities,
            limits.effect_budget,
            backend,
        )
        .map_err(super::WasmtimeHostError::EffectDenied)?;
        let mut store = wasmtime::Store::new(&engine, HostStoreData {
            limits: store_limits,
            dispatcher,
            last_effect_error: None,
        });
        store.limiter(|data| &mut data.limits);
        store
            .set_fuel(limits.turn_fuel_budget)
            .map_err(|e| super::WasmtimeHostError::InstantiationFailed(e.to_string()))?;

        let mut linker = wasmtime::Linker::new(&engine);
        super::bindings::link_typed_effect_imports(&mut linker)?;

        let instance = linker
            .instantiate(&mut store, &module)
            .map_err(|e| super::WasmtimeHostError::InstantiationFailed(e.to_string()))?;
        let memory = instance.get_memory(&mut store, "memory").ok_or(super::WasmtimeHostError::MissingMemoryExport)?;
        let initial_pages = u32::try_from(memory.size(&store))
            .map_err(|_| super::WasmtimeHostError::InvalidLimits("guest memory pages exceed u32".into()))?;
        if initial_pages == 0 || initial_pages > limits.max_memory_pages {
            return Err(super::WasmtimeHostError::MemoryPagesExceeded {
                observed: initial_pages,
                max_pages: limits.max_memory_pages,
            });
        }
        debug_assert!(!actor_id.is_empty());
        debug_assert!(initial_pages > 0 && initial_pages <= limits.max_memory_pages);

        Ok(Self {
            actor_id,
            host_arch,
            module_blake3,
            limits,
            _engine: engine,
            module,
            store,
            instance,
            committed_seq: 0,
            idempotency_keys: std::collections::BTreeSet::new(),
        })
    }

    /// Executes an idempotent guest turn export `fn(i64) -> i64` under fresh per-turn fuel limits.
    ///
    /// Already-committed `command_id`s are deduplicated immediately with ZERO guest execution and
    /// ZERO duplicate side effects.
    pub fn execute_turn_idempotent(
        &mut self,
        request: IdempotentTurnRequest<'_>,
    ) -> Result<super::WasmTurnOutcome, super::WasmtimeHostError> {
        if self.idempotency_keys.contains(request.command_id) {
            return Ok(super::WasmTurnOutcome {
                return_value: 0,
                deduplicated: true,
                committed_seq: self.committed_seq,
                fuel_consumed: 0,
            });
        }
        let next_seq = self.committed_seq.checked_add(1).ok_or(super::WasmtimeHostError::SequenceOverflow)?;
        let (return_value, fuel_consumed) = self.call_export_i64(request.export_name, request.arg)?;
        self.committed_seq = next_seq;
        self.idempotency_keys.insert(request.command_id.to_string());
        debug_assert!(self.idempotency_keys.contains(request.command_id));
        debug_assert_eq!(self.committed_seq, next_seq);
        Ok(super::WasmTurnOutcome {
            return_value,
            deduplicated: false,
            committed_seq: self.committed_seq,
            fuel_consumed,
        })
    }

    /// Invokes a guest export `fn(i64) -> i64` with strict per-call Wasmtime fuel accounting.
    pub fn call_export_i64(&mut self, export_name: &str, arg: i64) -> Result<(i64, u64), super::WasmtimeHostError> {
        self.store.data_mut().last_effect_error = None;
        self.store
            .set_fuel(self.limits.turn_fuel_budget)
            .map_err(|e| super::WasmtimeHostError::Trap(e.to_string()))?;
        let func = self
            .instance
            .get_typed_func::<i64, i64>(&mut self.store, export_name)
            .map_err(|_| super::WasmtimeHostError::MissingExport(export_name.to_string()))?;
        match func.call(&mut self.store, arg) {
            Ok(value) => {
                let remaining = self.store.get_fuel().map_err(|e| super::WasmtimeHostError::Trap(e.to_string()))?;
                let consumed = self.limits.turn_fuel_budget.saturating_sub(remaining);
                debug_assert!(remaining <= self.limits.turn_fuel_budget);
                debug_assert!(consumed <= self.limits.turn_fuel_budget);
                Ok((value, consumed))
            }
            Err(err) => {
                if let Some(effect_err) = self.store.data_mut().last_effect_error.take() {
                    return Err(super::WasmtimeHostError::EffectDenied(effect_err));
                }
                if err.downcast_ref::<wasmtime::Trap>() == Some(&wasmtime::Trap::OutOfFuel) {
                    return Err(super::WasmtimeHostError::FuelExhausted);
                }
                Err(super::WasmtimeHostError::Trap(err.to_string()))
            }
        }
    }

    /// Writes bytes directly into guest linear memory with strict bounds checking.
    pub fn write_linear_memory(&mut self, offset_bytes: u64, bytes: &[u8]) -> Result<(), super::WasmtimeHostError> {
        let offset_bytes = usize::try_from(offset_bytes)
            .map_err(|_| super::WasmtimeHostError::MemoryOutOfBounds("write offset exceeds platform usize".into()))?;
        let memory = self
            .instance
            .get_memory(&mut self.store, "memory")
            .ok_or(super::WasmtimeHostError::MissingMemoryExport)?;
        memory
            .write(&mut self.store, offset_bytes, bytes)
            .map_err(|e| super::WasmtimeHostError::MemoryOutOfBounds(e.to_string()))
    }

    /// Reads bytes directly from guest linear memory with strict bounds checking before allocation.
    pub fn read_linear_memory(&mut self, range: LinearMemoryRange) -> Result<Vec<u8>, super::WasmtimeHostError> {
        let offset_bytes = usize::try_from(range.offset_bytes)
            .map_err(|_| super::WasmtimeHostError::MemoryOutOfBounds("read offset exceeds platform usize".into()))?;
        let len = usize::try_from(range.length_bytes)
            .map_err(|_| super::WasmtimeHostError::MemoryOutOfBounds("read length exceeds platform usize".into()))?;
        let memory = self
            .instance
            .get_memory(&mut self.store, "memory")
            .ok_or(super::WasmtimeHostError::MissingMemoryExport)?;
        let mem_len = memory.data_size(&self.store);
        if offset_bytes.checked_add(len).is_none_or(|end| end > mem_len) {
            return Err(super::WasmtimeHostError::MemoryOutOfBounds(format!(
                "read range {offset_bytes}..+{len} exceeds linear memory size {mem_len}"
            )));
        }
        let mut buf = vec![0u8; len];
        memory
            .read(&self.store, offset_bytes, &mut buf)
            .map_err(|e| super::WasmtimeHostError::MemoryOutOfBounds(e.to_string()))?;
        debug_assert_eq!(buf.len(), len);
        debug_assert!(offset_bytes.saturating_add(len) <= mem_len);
        Ok(buf)
    }

    pub fn actor_id(&self) -> &str {
        &self.actor_id
    }

    pub const fn host_arch(&self) -> super::PortableArch {
        self.host_arch
    }

    pub fn module_blake3(&self) -> &str {
        &self.module_blake3
    }

    pub const fn committed_seq(&self) -> u64 {
        self.committed_seq
    }

    pub fn idempotency_keys(&self) -> &std::collections::BTreeSet<String> {
        &self.idempotency_keys
    }

    pub fn effect_profile_id(&self) -> &'static str {
        crate::guest_sdk::EFFECT_PROFILE_ID
    }

    pub fn receipts(&self) -> &[crate::guest_sdk::EffectAuditReceipt] {
        self.store.data().dispatcher.receipts()
    }
}
