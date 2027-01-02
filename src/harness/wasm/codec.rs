use super::*;

pub(super) fn execute_preserves_abi(
    target: AbiTarget<'_>,
    instance: &wasmtime::Instance,
    store: &mut Store<WasmExecutionState>,
    actor_input: &PreservesValue,
) -> Result<AbiReceipt> {
    let AbiTarget { actor_id, export } = target;
    let parts = parts(target, instance, store)?;
    let written = write_input(InputWrite {
        actor_id,
        memory: &parts.memory,
        store,
        alloc: &parts.alloc,
        actor_input,
    })?;
    let descriptor = parts.func.call(&mut *store, (written.ptr, written.len)).map_err(|error| {
        Failure::invalid_harness(format!(
            "Wasm executor actor {actor_id} export {export} trapped under molten.wasm.abi.v1: {error}"
        ))
    })?;
    parts.dealloc.call(&mut *store, (written.ptr, written.len)).map_err(|error| {
        Failure::invalid_harness(format!("Wasm executor actor {actor_id} deallocator trapped: {error}"))
    })?;
    let output = read_output(OutputRead {
        actor_id,
        memory: &parts.memory,
        store,
        dealloc: &parts.dealloc,
        descriptor,
    })?;
    let input_ref = canonical_hash(actor_input)?;
    debug_assert!(!input_ref.is_empty());
    debug_assert!(!output.output_ref.is_empty());
    Ok(AbiReceipt {
        input_ref,
        output_ref: output.output_ref,
        output_bytes: output.bytes,
    })
}

pub(super) struct Parts {
    pub(super) memory: Memory,
    pub(super) alloc: wasmtime::TypedFunc<i32, i32>,
    pub(super) dealloc: wasmtime::TypedFunc<(i32, i32), ()>,
    pub(super) func: wasmtime::TypedFunc<(i32, i32), i64>,
}

pub(super) struct Written {
    pub(super) ptr: i32,
    pub(super) len: i32,
}

pub(super) struct Output {
    pub(super) output_ref: String,
    pub(super) bytes: u64,
}

pub(super) struct InputWrite<'a, 'b> {
    pub(super) actor_id: &'a str,
    pub(super) memory: &'a Memory,
    pub(super) store: &'b mut Store<WasmExecutionState>,
    pub(super) alloc: &'a wasmtime::TypedFunc<i32, i32>,
    pub(super) actor_input: &'a PreservesValue,
}

pub(super) struct OutputRead<'a, 'b> {
    pub(super) actor_id: &'a str,
    pub(super) memory: &'a Memory,
    pub(super) store: &'b mut Store<WasmExecutionState>,
    pub(super) dealloc: &'a wasmtime::TypedFunc<(i32, i32), ()>,
    pub(super) descriptor: i64,
}

pub(super) fn parts(
    target: AbiTarget<'_>,
    instance: &wasmtime::Instance,
    store: &mut Store<WasmExecutionState>,
) -> Result<Parts> {
    let AbiTarget { actor_id, export } = target;
    let memory = instance.get_memory(&mut *store, "memory").ok_or_else(|| {
        Failure::invalid_harness(format!(
            "Wasm executor actor {actor_id} uses molten.wasm.abi.v1 but does not export memory"
        ))
    })?;
    let alloc = instance.get_typed_func::<i32, i32>(&mut *store, "molten_alloc").map_err(|error| {
        Failure::invalid_harness(format!(
            "Wasm executor actor {actor_id} missing molten.wasm.abi.v1 allocator export molten_alloc: {error}"
        ))
    })?;
    let dealloc = instance.get_typed_func::<(i32, i32), ()>(&mut *store, "molten_dealloc").map_err(|error| {
        Failure::invalid_harness(format!(
            "Wasm executor actor {actor_id} missing molten.wasm.abi.v1 deallocator export molten_dealloc: {error}"
        ))
    })?;
    let func = instance
        .get_typed_func::<(i32, i32), i64>(&mut *store, export)
        .map_err(|error| {
            Failure::invalid_harness(format!(
                "Wasm executor actor {actor_id} export {export} must use molten.wasm.abi.v1 signature (i32,i32)->i64: {error}"
            ))
        })?;
    debug_assert!(!actor_id.is_empty());
    debug_assert!(!export.is_empty());
    Ok(Parts {
        memory,
        alloc,
        dealloc,
        func,
    })
}

pub(super) fn write_input(input: InputWrite<'_, '_>) -> Result<Written> {
    let input_bytes = canonical_bytes(input.actor_input)?;
    if input_bytes.len() > WASM_ABI_MAX_INPUT_BYTES {
        return Err(Failure::invalid_harness(format!(
            "Wasm executor actor {} input bytes exceed molten.wasm.abi.v1 limit",
            input.actor_id
        )));
    }
    let input_len = i32::try_from(input_bytes.len()).map_err(|_| {
        Failure::invalid_harness(format!("Wasm executor actor {} input length does not fit i32", input.actor_id))
    })?;
    let input_ptr = input.alloc.call(&mut *input.store, input_len).map_err(|error| {
        Failure::invalid_harness(format!("Wasm executor actor {} allocator trapped: {error}", input.actor_id))
    })?;
    write_memory_checked(input.actor_id, input.memory, &mut *input.store, input_ptr, &input_bytes)?;
    debug_assert!(input_bytes.len() <= WASM_ABI_MAX_INPUT_BYTES);
    debug_assert!(input_len >= 0);
    Ok(Written {
        ptr: input_ptr,
        len: input_len,
    })
}

pub(super) fn read_output(input: OutputRead<'_, '_>) -> Result<Output> {
    let (output_ptr, output_len) = decode_descriptor(input.actor_id, input.descriptor)?;
    if output_len > WASM_ABI_MAX_OUTPUT_BYTES {
        return Err(Failure::invalid_harness(format!(
            "Wasm executor actor {} output bytes exceed molten.wasm.abi.v1 limit",
            input.actor_id
        )));
    }
    let output_bytes = read_memory_checked(input.actor_id, input.memory, &mut *input.store, output_ptr, output_len)?;
    let output_value = parse_canonical_bytes(&output_bytes).map_err(|error| {
        Failure::invalid_harness(format!(
            "Wasm executor actor {} returned invalid canonical Preserves output bytes: {error}",
            input.actor_id
        ))
    })?;
    let output_ref = canonical_hash(&output_value)?;
    let output_len_i32 = i32::try_from(output_len).map_err(|error| {
        Failure::invalid_harness(format!(
            "Wasm executor actor {} output length cannot be passed to deallocator: {error}",
            input.actor_id
        ))
    })?;
    input.dealloc.call(&mut *input.store, (output_ptr, output_len_i32)).map_err(|error| {
        Failure::invalid_harness(format!("Wasm executor actor {} output deallocator trapped: {error}", input.actor_id))
    })?;
    debug_assert!(output_len <= WASM_ABI_MAX_OUTPUT_BYTES);
    debug_assert!(!output_ref.is_empty());
    Ok(Output {
        output_ref,
        bytes: output_len as u64,
    })
}

pub(super) fn validate_hostcall_preserves_bytes(
    caller: &mut Caller<'_, WasmExecutionState>,
    slice: GuestSlice,
) -> wasmtime::Result<()> {
    let memory = caller
        .get_export("memory")
        .and_then(|export| export.into_memory())
        .ok_or_else(|| wasmtime::format_err!("molten.wasm.abi.v1 hostcall missing exported memory"))?;
    let bytes = read_memory_raw(&memory, &mut *caller, slice).map_err(|error| wasmtime::format_err!("{error}"))?;
    if bytes.len() > WASM_ABI_MAX_HOSTCALL_BYTES {
        return Err(wasmtime::format_err!("molten.wasm.abi.v1 hostcall request exceeds byte limit"));
    }
    parse_canonical_bytes(&bytes)
        .map_err(|error| wasmtime::format_err!("invalid canonical Preserves hostcall bytes: {error}"))?;
    Ok(())
}

pub(super) fn write_hostcall_response_bytes(
    caller: &mut Caller<'_, WasmExecutionState>,
    response_bytes: &[u8],
) -> wasmtime::Result<()> {
    let memory = caller
        .get_export("memory")
        .and_then(|export| export.into_memory())
        .ok_or_else(|| wasmtime::format_err!("molten.wasm.abi.v1 hostcall missing exported memory"))?;
    memory
        .write(caller, WASM_ABI_HOSTCALL_RESPONSE_PTR, response_bytes)
        .map_err(|_| wasmtime::format_err!("molten.wasm.abi.v1 hostcall response pointer out of guest memory bounds"))
}

pub(super) fn module_exports(bytes: &[u8]) -> Result<Vec<(String, ExternalKind)>> {
    let mut exports = Vec::with_capacity(WASM_MAX_EXPORTS);
    for payload in Parser::new(0).parse_all(bytes) {
        if let Payload::ExportSection(section) =
            payload.map_err(|error| Failure::invalid_harness(format!("wasm export parse failed: {error}")))?
        {
            for export in section {
                let export =
                    export.map_err(|error| Failure::invalid_harness(format!("wasm export parse failed: {error}")))?;
                if exports.len() >= WASM_MAX_EXPORTS {
                    return Err(Failure::invalid_harness(format!(
                        "wasm module declares more than {WASM_MAX_EXPORTS} exports"
                    )));
                }
                exports.push((export.name, export.kind));
            }
        }
    }
    debug_assert!(exports.len() <= WASM_MAX_EXPORTS);
    debug_assert!(!bytes.is_empty());
    Ok(exports.into_iter().map(|(name, kind)| (name.to_string(), kind)).collect())
}

pub(super) fn decode_descriptor(actor_id: &str, descriptor: i64) -> Result<(i32, usize)> {
    let raw = u64::from_ne_bytes(descriptor.to_ne_bytes());
    let ptr_u64 = raw >> 32;
    let len_u64 = raw & 0xffff_ffff;
    let ptr_u32 = u32::try_from(ptr_u64).map_err(|error| {
        Failure::invalid_harness(format!("Wasm executor actor {actor_id} ABI pointer out of range: {error}"))
    })?;
    let len_u32 = u32::try_from(len_u64).map_err(|error| {
        Failure::invalid_harness(format!("Wasm executor actor {actor_id} ABI length out of range: {error}"))
    })?;
    let ptr = i32::try_from(ptr_u32).map_err(|_| {
        Failure::invalid_harness(format!("Wasm executor actor {actor_id} returned negative ABI pointer"))
    })?;
    let len = usize::try_from(len_u32).map_err(|error| {
        Failure::invalid_harness(format!("Wasm executor actor {actor_id} ABI length unsupported: {error}"))
    })?;
    Ok((ptr, len))
}

pub(super) fn write_memory_checked(
    actor_id: &str,
    memory: &Memory,
    store: &mut Store<WasmExecutionState>,
    ptr: i32,
    bytes: &[u8],
) -> Result<()> {
    let ptr = usize::try_from(ptr).map_err(|_| {
        Failure::invalid_harness(format!("Wasm executor actor {actor_id} returned negative ABI pointer"))
    })?;
    memory.write(store, ptr, bytes).map_err(|_| {
        Failure::invalid_harness(format!(
            "Wasm executor actor {actor_id} ABI pointer/length is out of guest memory bounds"
        ))
    })
}

pub(super) fn read_memory_checked(
    actor_id: &str,
    memory: &Memory,
    store: &mut Store<WasmExecutionState>,
    ptr: i32,
    len: usize,
) -> Result<Vec<u8>> {
    let ptr = usize::try_from(ptr).map_err(|_| {
        Failure::invalid_harness(format!("Wasm executor actor {actor_id} returned negative ABI pointer"))
    })?;
    let mut bytes = vec![0; len];
    memory.read(store, ptr, &mut bytes).map_err(|_| {
        Failure::invalid_harness(format!(
            "Wasm executor actor {actor_id} ABI pointer/length is out of guest memory bounds"
        ))
    })?;
    Ok(bytes)
}

pub(super) fn read_memory_raw<T>(memory: &Memory, store: T, slice: GuestSlice) -> std::result::Result<Vec<u8>, String>
where T: wasmtime::AsContext {
    let ptr = usize::try_from(slice.ptr).map_err(|_| "negative ABI pointer".to_string())?;
    let len = usize::try_from(slice.len).map_err(|_| "negative ABI length".to_string())?;
    let mut bytes = vec![0; len];
    memory
        .read(store, ptr, &mut bytes)
        .map_err(|_| "ABI pointer/length is out of guest memory bounds".to_string())?;
    Ok(bytes)
}
