//! Wasmtime hostcall import linking and bounds-checked typed effect dispatch bridging.

use crate::guest_sdk::EffectBackend;

/// Default response buffer offset used by the 2-argument `molten:hostcall::effect-request` import.
pub(super) const HOSTCALL_RESPONSE_OFFSET: usize = 4096;

pub(super) fn link_typed_effect_imports<B: EffectBackend + 'static>(
    linker: &mut wasmtime::Linker<super::driver::HostStoreData<B>>,
) -> Result<(), super::WasmtimeHostError> {
    linker
        .func_wrap(
            super::WASMTIME_EFFECT_IMPORT_MODULE,
            crate::guest_sdk::EFFECT_HOSTCALL_NAME,
            |mut caller: wasmtime::Caller<'_, super::driver::HostStoreData<B>>,
             req_ptr: i32,
             req_len: i32,
             resp_ptr: i32,
             resp_cap: i32|
             -> wasmtime::Result<i32> {
                handle_effect_import(&mut caller, EffectHostcallArgs {
                    req_ptr,
                    req_len,
                    resp_ptr,
                    resp_cap,
                })
            },
        )
        .map_err(|e| super::WasmtimeHostError::InstantiationFailed(e.to_string()))?;

    linker
        .func_wrap(
            super::WASMTIME_HOSTCALL_IMPORT_MODULE,
            crate::guest_sdk::EFFECT_HOSTCALL_NAME,
            |mut caller: wasmtime::Caller<'_, super::driver::HostStoreData<B>>,
             req_ptr: i32,
             req_len: i32|
             -> wasmtime::Result<i64> {
                let Some(wasmtime::Extern::Memory(memory)) = caller.get_export("memory") else {
                    return Err(wasmtime::format_err!("guest module missing exported linear memory"));
                };
                let mem_len = memory.data_size(&caller);
                if HOSTCALL_RESPONSE_OFFSET >= mem_len {
                    caller.data_mut().last_effect_error = Some(crate::guest_sdk::EffectDispatchError::MemoryExceeded {
                        requested: 1,
                        remaining: 0,
                    });
                    return Err(wasmtime::format_err!("hostcall response offset out of guest linear memory bounds"));
                }
                let max_resp = caller.data().dispatcher.budget().max_payload_bytes;
                let available = crate::usize_to_u64(mem_len.saturating_sub(HOSTCALL_RESPONSE_OFFSET));
                let clamped_cap = max_resp.min(available);
                let resp_cap = i32::try_from(clamped_cap)
                    .map_err(|_| wasmtime::format_err!("hostcall response capacity exceeds i32"))?;
                let resp_ptr = i32::try_from(HOSTCALL_RESPONSE_OFFSET)
                    .map_err(|_| wasmtime::format_err!("hostcall response offset exceeds i32"))?;
                let written = handle_effect_import(&mut caller, EffectHostcallArgs {
                    req_ptr,
                    req_len,
                    resp_ptr,
                    resp_cap,
                })?;
                let packed = ((HOSTCALL_RESPONSE_OFFSET as u64) << 32) | (written as u64);
                Ok(packed as i64)
            },
        )
        .map_err(|e| super::WasmtimeHostError::InstantiationFailed(e.to_string()))?;
    debug_assert!(!super::WASMTIME_EFFECT_IMPORT_MODULE.is_empty());
    debug_assert!(!crate::guest_sdk::EFFECT_HOSTCALL_NAME.is_empty());
    Ok(())
}

struct EffectHostcallArgs {
    req_ptr: i32,
    req_len: i32,
    resp_ptr: i32,
    resp_cap: i32,
}

fn handle_effect_import<B: EffectBackend + 'static>(
    caller: &mut wasmtime::Caller<'_, super::driver::HostStoreData<B>>,
    args: EffectHostcallArgs,
) -> wasmtime::Result<i32> {
    let req_offset_bytes = usize::try_from(args.req_ptr)
        .map_err(|_| wasmtime::format_err!("negative pointer or length in typed effect hostcall"))?;
    let req_size_bytes = usize::try_from(args.req_len)
        .map_err(|_| wasmtime::format_err!("negative pointer or length in typed effect hostcall"))?;
    let resp_offset_bytes = usize::try_from(args.resp_ptr)
        .map_err(|_| wasmtime::format_err!("negative pointer or length in typed effect hostcall"))?;
    let resp_capacity_bytes = usize::try_from(args.resp_cap)
        .map_err(|_| wasmtime::format_err!("negative pointer or length in typed effect hostcall"))?;

    let max_payload = caller.data().dispatcher.budget().max_payload_bytes;
    let req_bytes_u64 = crate::usize_to_u64(req_size_bytes);
    if req_bytes_u64 > max_payload {
        caller.data_mut().last_effect_error = Some(crate::guest_sdk::EffectDispatchError::PayloadLimitExceeded {
            observed: req_bytes_u64,
            max_bytes: max_payload,
        });
        return Err(wasmtime::format_err!("typed effect request exceeds max_payload_bytes"));
    }

    let Some(wasmtime::Extern::Memory(memory)) = caller.get_export("memory") else {
        return Err(wasmtime::format_err!("guest module missing exported linear memory"));
    };
    let mem_len = memory.data_size(&*caller);
    if req_offset_bytes.checked_add(req_size_bytes).is_none_or(|end| end > mem_len) {
        caller.data_mut().last_effect_error = Some(crate::guest_sdk::EffectDispatchError::MemoryExceeded {
            requested: req_bytes_u64,
            remaining: crate::usize_to_u64(mem_len.saturating_sub(req_offset_bytes)),
        });
        return Err(wasmtime::format_err!("effect request buffer out of guest linear memory bounds"));
    }
    if resp_offset_bytes.checked_add(resp_capacity_bytes).is_none_or(|end| end > mem_len) {
        caller.data_mut().last_effect_error = Some(crate::guest_sdk::EffectDispatchError::MemoryExceeded {
            requested: crate::usize_to_u64(resp_capacity_bytes),
            remaining: crate::usize_to_u64(mem_len.saturating_sub(resp_offset_bytes)),
        });
        return Err(wasmtime::format_err!("effect response buffer out of guest linear memory bounds"));
    }

    let mut req_bytes = vec![0u8; req_size_bytes];
    memory
        .read(&*caller, req_offset_bytes, &mut req_bytes)
        .map_err(|e| wasmtime::format_err!("effect request memory read failed: {e}"))?;

    let reply_bytes = match caller.data_mut().dispatcher.dispatch_wire(&req_bytes) {
        Ok(bytes) => bytes,
        Err(err) => {
            let msg = format!("typed effect denied: {err:?}");
            caller.data_mut().last_effect_error = Some(err);
            return Err(wasmtime::format_err!("{msg}"));
        }
    };

    if reply_bytes.len() > resp_capacity_bytes {
        caller.data_mut().last_effect_error = Some(crate::guest_sdk::EffectDispatchError::MemoryExceeded {
            requested: crate::usize_to_u64(reply_bytes.len()),
            remaining: crate::usize_to_u64(resp_capacity_bytes),
        });
        return Err(wasmtime::format_err!("typed effect response exceeds guest buffer capacity"));
    }
    memory
        .write(&mut *caller, resp_offset_bytes, &reply_bytes)
        .map_err(|e| wasmtime::format_err!("effect response memory write failed: {e}"))?;
    debug_assert!(reply_bytes.len() <= resp_capacity_bytes);
    debug_assert!(req_bytes_u64 <= max_payload);
    i32::try_from(reply_bytes.len()).map_err(|_| wasmtime::format_err!("effect response length exceeds i32"))
}
