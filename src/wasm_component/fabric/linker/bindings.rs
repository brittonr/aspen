//! Per-interface Wasmtime 49 component linker bindings for `aspen:fabric@1.0.0`.
// r[impl molten.wasm_component.admitted_fabric_effect_world]
// r[impl molten.system_extension.fabric_component_execution]

/// Binds the admitted `aspen:fabric@1.0.0` imports onto a Wasmtime 49 component `Linker`.
pub(super) fn bind_admitted_imports(
    linker: &mut wasmtime::component::Linker<super::StoreState>,
    admitted_imports: &[String],
) -> molten_wasm_policy_core::fabric::Result<()> {
    for import_name in admitted_imports {
        match import_name.as_str() {
            "aspen:fabric/state@1.0.0" => bind_state_interface(linker)?,
            "aspen:fabric/actor@1.0.0" => bind_actor_interface(linker)?,
            "aspen:fabric/time@1.0.0" => bind_time_interface(linker)?,
            "aspen:fabric/blob@1.0.0" => bind_blob_interface(linker)?,
            "aspen:fabric/dataspace@1.0.0" => bind_dataspace_interface(linker)?,
            "aspen:fabric/telemetry@1.0.0" => bind_telemetry_interface(linker)?,
            other => {
                return Err(molten_wasm_policy_core::fabric::Denial::new(
                    molten_wasm_policy_core::fabric::DenialClass::UndeclaredImport,
                    format!("refusing to bind undeclared import {other}"),
                ));
            }
        }
    }
    Ok(())
}

fn bind_state_interface(
    linker: &mut wasmtime::component::Linker<super::StoreState>,
) -> molten_wasm_policy_core::fabric::Result<()> {
    let mut inst = linker.instance("aspen:fabric/state@1.0.0").map_err(link_denial)?;
    inst.func_wrap_async(
        "put",
        |mut store: wasmtime::StoreContextMut<'_, super::StoreState>, (key, value): (String, Vec<u8>)| {
            Box::new(async move {
                let result = super::dispatch_store_call(store.data_mut(), super::DispatchCallInput {
                    operation: molten_wasm_policy_core::fabric::Operation::StatePut,
                    resource: format!("molten://state/{key}"),
                    request_bytes: value,
                    timeout_override_ms: None,
                })
                .await;
                Ok((result.map(|bytes| molten_preserves_core::identity::ContentRef::of_bytes(&bytes).into_string()),))
            })
        },
    )
    .map_err(link_denial)?;
    inst.func_wrap_async("get", |mut store: wasmtime::StoreContextMut<'_, super::StoreState>, (key,): (String,)| {
        Box::new(async move {
            let result = super::dispatch_store_call(store.data_mut(), super::DispatchCallInput {
                operation: molten_wasm_policy_core::fabric::Operation::StateGet,
                resource: format!("molten://state/{key}"),
                request_bytes: canonical_string_payload(crate::codec::FieldLabel("state-get"), &key),
                timeout_override_ms: None,
            })
            .await;
            Ok((result.map(Some),))
        })
    })
    .map_err(link_denial)?;
    debug_assert_eq!(
        molten_wasm_policy_core::fabric::Operation::StatePut.interface().resource_prefix(),
        "molten://state/"
    );
    debug_assert_eq!(
        molten_wasm_policy_core::fabric::Operation::StateGet.interface().resource_prefix(),
        "molten://state/"
    );
    Ok(())
}

fn bind_actor_interface(
    linker: &mut wasmtime::component::Linker<super::StoreState>,
) -> molten_wasm_policy_core::fabric::Result<()> {
    let mut inst = linker.instance("aspen:fabric/actor@1.0.0").map_err(link_denial)?;
    inst.func_wrap_async(
        "call",
        |mut store: wasmtime::StoreContextMut<'_, super::StoreState>,
         (target, message, timeout_ms): (String, Vec<u8>, u64)| {
            Box::new(async move {
                let result = super::dispatch_store_call(store.data_mut(), super::DispatchCallInput {
                    operation: molten_wasm_policy_core::fabric::Operation::ActorCall,
                    resource: format!("molten://actor/{target}"),
                    request_bytes: message,
                    timeout_override_ms: Some(timeout_ms),
                })
                .await;
                Ok((result,))
            })
        },
    )
    .map_err(link_denial)?;
    inst.func_wrap_async("self-id", |mut store: wasmtime::StoreContextMut<'_, super::StoreState>, (): ()| {
        Box::new(async move {
            let result = super::dispatch_store_call(store.data_mut(), super::DispatchCallInput {
                operation: molten_wasm_policy_core::fabric::Operation::ActorSelfId,
                resource: "molten://actor/self".to_string(),
                request_bytes: canonical_string_payload(crate::codec::FieldLabel("actor-self-id"), "self"),
                timeout_override_ms: None,
            })
            .await;
            Ok((result.map(|bytes| molten_preserves_core::identity::ContentRef::of_bytes(&bytes).into_string()),))
        })
    })
    .map_err(link_denial)?;
    debug_assert_eq!(
        molten_wasm_policy_core::fabric::Operation::ActorCall.interface().resource_prefix(),
        "molten://actor/"
    );
    debug_assert_eq!(
        molten_wasm_policy_core::fabric::Operation::ActorSelfId.interface().resource_prefix(),
        "molten://actor/"
    );
    Ok(())
}

fn bind_time_interface(
    linker: &mut wasmtime::component::Linker<super::StoreState>,
) -> molten_wasm_policy_core::fabric::Result<()> {
    let mut inst = linker.instance("aspen:fabric/time@1.0.0").map_err(link_denial)?;
    inst.func_wrap_async("logical-now", |mut store: wasmtime::StoreContextMut<'_, super::StoreState>, (): ()| {
        Box::new(async move {
            let result = super::dispatch_store_call(store.data_mut(), super::DispatchCallInput {
                operation: molten_wasm_policy_core::fabric::Operation::TimeLogicalNow,
                resource: "molten://time/clock".to_string(),
                request_bytes: canonical_string_payload(crate::codec::FieldLabel("time-logical-now"), "now"),
                timeout_override_ms: None,
            })
            .await
            .and_then(|bytes| {
                u64::try_from(bytes.len()).map_err(|_| super::WitHostError {
                    class: super::WitHostErrorClass::HostFault,
                    code: "host-fault".to_string(),
                    detail: "logical-now payload length overflow".to_string(),
                })
            });
            Ok((result,))
        })
    })
    .map_err(link_denial)?;
    debug_assert_eq!(
        molten_wasm_policy_core::fabric::Operation::TimeLogicalNow.interface().resource_prefix(),
        "molten://time/"
    );
    debug_assert!(!molten_wasm_policy_core::fabric::Operation::TimeLogicalNow.ucan_ability().is_empty());
    Ok(())
}

fn bind_blob_interface(
    linker: &mut wasmtime::component::Linker<super::StoreState>,
) -> molten_wasm_policy_core::fabric::Result<()> {
    let mut inst = linker.instance("aspen:fabric/blob@1.0.0").map_err(link_denial)?;
    inst.func_wrap_async(
        "has",
        |mut store: wasmtime::StoreContextMut<'_, super::StoreState>, (object_ref,): (String,)| {
            Box::new(async move {
                let result = super::dispatch_store_call(store.data_mut(), super::DispatchCallInput {
                    operation: molten_wasm_policy_core::fabric::Operation::BlobHas,
                    resource: format!("molten://blob/{object_ref}"),
                    request_bytes: canonical_string_payload(crate::codec::FieldLabel("blob-has"), &object_ref),
                    timeout_override_ms: None,
                })
                .await;
                Ok((result.map(|bytes| !bytes.is_empty()),))
            })
        },
    )
    .map_err(link_denial)?;
    debug_assert_eq!(
        molten_wasm_policy_core::fabric::Operation::BlobHas.interface().resource_prefix(),
        "molten://blob/"
    );
    debug_assert!(!molten_wasm_policy_core::fabric::Operation::BlobHas.ucan_ability().is_empty());
    Ok(())
}

fn bind_dataspace_interface(
    linker: &mut wasmtime::component::Linker<super::StoreState>,
) -> molten_wasm_policy_core::fabric::Result<()> {
    let mut inst = linker.instance("aspen:fabric/dataspace@1.0.0").map_err(link_denial)?;
    inst.func_wrap_async(
        "assert-fact",
        |mut store: wasmtime::StoreContextMut<'_, super::StoreState>, (assertion,): (Vec<u8>,)| {
            Box::new(async move {
                let result = super::dispatch_store_call(store.data_mut(), super::DispatchCallInput {
                    operation: molten_wasm_policy_core::fabric::Operation::DataspaceAssert,
                    resource: "molten://dataspace/default".to_string(),
                    request_bytes: assertion,
                    timeout_override_ms: None,
                })
                .await;
                Ok((result.map(|bytes| molten_preserves_core::identity::ContentRef::of_bytes(&bytes).into_string()),))
            })
        },
    )
    .map_err(link_denial)?;
    debug_assert_eq!(
        molten_wasm_policy_core::fabric::Operation::DataspaceAssert.interface().resource_prefix(),
        "molten://dataspace/"
    );
    debug_assert!(!molten_wasm_policy_core::fabric::Operation::DataspaceAssert.ucan_ability().is_empty());
    Ok(())
}

fn bind_telemetry_interface(
    linker: &mut wasmtime::component::Linker<super::StoreState>,
) -> molten_wasm_policy_core::fabric::Result<()> {
    let mut inst = linker.instance("aspen:fabric/telemetry@1.0.0").map_err(link_denial)?;
    inst.func_wrap_async(
        "emit",
        |mut store: wasmtime::StoreContextMut<'_, super::StoreState>, (event_name, attributes): (String, Vec<u8>)| {
            Box::new(async move {
                let result = super::dispatch_store_call(store.data_mut(), super::DispatchCallInput {
                    operation: molten_wasm_policy_core::fabric::Operation::TelemetryEmit,
                    resource: format!("molten://telemetry/{event_name}"),
                    request_bytes: attributes,
                    timeout_override_ms: None,
                })
                .await;
                Ok((result.map(|_| ()),))
            })
        },
    )
    .map_err(link_denial)?;
    debug_assert_eq!(
        molten_wasm_policy_core::fabric::Operation::TelemetryEmit.interface().resource_prefix(),
        "molten://telemetry/"
    );
    debug_assert!(!molten_wasm_policy_core::fabric::Operation::TelemetryEmit.ucan_ability().is_empty());
    Ok(())
}

fn canonical_string_payload(label: crate::codec::FieldLabel<'_>, value: &str) -> Vec<u8> {
    let record =
        molten_preserves_core::build::record(label.as_str(), vec![molten_preserves_core::build::string(value)]);
    molten_preserves_core::writer::encode_canonical(&record)
}

fn link_denial(error: wasmtime::Error) -> molten_wasm_policy_core::fabric::Denial {
    molten_wasm_policy_core::fabric::Denial::new(
        molten_wasm_policy_core::fabric::DenialClass::InvalidImportSurface,
        format!("wasmtime 49 fabric linker binding failed: {error}"),
    )
}
