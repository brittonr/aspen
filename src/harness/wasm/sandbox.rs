use super::*;

#[derive(Clone, Copy)]
pub(super) struct AbiTarget<'a> {
    pub(super) actor_id: &'a str,
    pub(super) export: &'a str,
}

#[derive(Clone, Copy)]
pub(super) struct GuestSlice {
    pub(super) ptr: i32,
    pub(super) len: i32,
}

#[derive(Clone, Copy)]
pub(super) struct HostcallCheck<'a> {
    pub(super) operation: &'a str,
    pub(super) hostcall: &'a str,
}

pub(super) fn new_store(engine: &Engine, actor_id: &str) -> Result<Store<WasmExecutionState>> {
    let limits = StoreLimitsBuilder::new()
        .memory_size(WASM_MEMORY_LIMIT_BYTES)
        .table_elements(WASM_TABLE_ELEMENT_LIMIT)
        .instances(1)
        .memories(1)
        .tables(1)
        .trap_on_grow_failure(true)
        .build();
    let mut store = Store::new(engine, WasmExecutionState {
        hostcalls: Vec::new(),
        denied_hostcall: None,
        limits,
    });
    store.limiter(|state| &mut state.limits);
    store.set_fuel(WASM_FUEL_LIMIT).map_err(|error| {
        Failure::invalid_harness(format!("Wasm executor fuel setup failed for actor {actor_id}: {error}"))
    })?;
    debug_assert!(!actor_id.is_empty());
    debug_assert!(store.data().hostcalls.is_empty());
    Ok(store)
}

pub(super) fn require_single_call(
    hostcalls: &[String],
    prepared: &Prepared<'_>,
    sequence: u64,
    step_ref: &str,
) -> Result<()> {
    let expected = std::slice::from_ref(&prepared.operation);
    if hostcalls != expected {
        return Err(Failure::invalid_harness(format!(
            "Wasm executor actor {} requested hostcalls {:?}, expected exactly {:?} for step {sequence} ({step_ref})",
            prepared.actor_id, hostcalls, expected
        )));
    }
    Ok(())
}

// r[impl molten.wasm.harness_nan_canonicalization_and_sync_call_limit]
/// Admit one hostcall dispatch inside the trampoline, before any effect.
///
/// A step admits exactly one call of its own operation. A second call, or a
/// call of another operation, is denied synchronously: nothing is recorded,
/// no response is written into guest memory, and the guest traps.
pub(super) fn admit_single_hostcall(state: &mut WasmExecutionState, check: HostcallCheck<'_>) -> wasmtime::Result<()> {
    let HostcallCheck { operation, hostcall } = check;
    if !state.hostcalls.is_empty() || hostcall != operation {
        state.denied_hostcall = Some(hostcall.to_string());
        return Err(wasmtime::format_err!(
            "molten.wasm.abi.v1 single-call limit denied hostcall {hostcall} before dispatch"
        ));
    }
    state.hostcalls.push(hostcall.to_string());
    Ok(())
}

pub(super) fn invoke_actor_export(
    prepared: &Prepared<'_>,
    instance: &wasmtime::Instance,
    store: &mut Store<WasmExecutionState>,
    actor_input: &PreservesValue,
) -> Result<Option<AbiReceipt>> {
    if prepared.has_preserves_abi {
        return execute_preserves_abi(
            AbiTarget {
                actor_id: prepared.actor_id,
                export: &prepared.export,
            },
            instance,
            store,
            actor_input,
        )
        .map(Some);
    }
    debug_assert!(!prepared.has_preserves_abi);
    debug_assert!(!prepared.export.is_empty());
    instance
        .get_typed_func::<(), ()>(&mut *store, &prepared.export)
        .map_err(|error| {
            Failure::invalid_harness(format!(
                "Wasm executor actor {} missing required export {} for hostcall operation {}: {error}",
                prepared.actor_id, prepared.export, prepared.operation
            ))
        })?
        .call(store, ())
        .map(|()| None)
        .map_err(|error| {
            Failure::invalid_harness(format!(
                "Wasm executor actor {} export {} trapped while requesting hostcall {}: {error}",
                prepared.actor_id, prepared.export, prepared.operation
            ))
        })
}
