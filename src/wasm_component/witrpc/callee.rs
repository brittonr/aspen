//! Wasmtime 49 component-backed callee handler for `molten-fabric-wit-rpc-v1`.
// r[impl molten.component_rpc.wasmtime49_pooled_wit_rpc]

const CALLEE_MAX_MEMORY_BYTES: usize = 4_194_304;
const CALLEE_EPOCH_DEADLINE_TICKS: u64 = 1_000;

/// Wasmtime 49 component-backed handler executing admitted Mantle-materialized Wasm components
/// per unary RPC invocation with bounded fuel and memory.
pub struct WasmtimeHandler {
    engine: wasmtime::Engine,
    component: wasmtime::component::Component,
}

impl WasmtimeHandler {
    pub fn build(
        profile: &molten_wasm_policy_core::fabric::profile::Runtime,
        component_bytes: &[u8],
    ) -> Result<Self, molten_wasm_policy_core::witrpc::model::DenialReceipt> {
        let engine = super::super::fabric::profile::build_wasmtime_engine(profile).map_err(|error| {
            molten_wasm_policy_core::witrpc::planning::build_denial_receipt(
                molten_wasm_policy_core::witrpc::model::DenialClass::InvalidProfile,
                format!("wasmtime 49 RPC engine construction failed: {error}"),
            )
        })?;
        let component = wasmtime::component::Component::new(&engine, component_bytes).map_err(|error| {
            molten_wasm_policy_core::witrpc::planning::build_denial_receipt(
                molten_wasm_policy_core::witrpc::model::DenialClass::LooseArtifactDenied,
                format!("wasmtime 49 callee component compile failed: {error}"),
            )
        })?;
        Ok(Self { engine, component })
    }
}

impl super::dispatcher::CalleeHandler for WasmtimeHandler {
    fn invoke(
        &self,
        invocation: super::dispatcher::CalleeInvocation,
    ) -> super::dispatcher::CalleeFuture<
        '_,
        Result<super::dispatcher::CalleeOutput, molten_wasm_policy_core::witrpc::model::DenialReceipt>,
    > {
        Box::pin(async move {
            let limits = wasmtime::StoreLimitsBuilder::new()
                .memory_size(CALLEE_MAX_MEMORY_BYTES)
                .instances(16)
                .memories(4)
                .tables(4)
                .build();
            let mut store = wasmtime::Store::new(&self.engine, limits);
            store.limiter(|data| data);
            store.set_fuel(invocation.plan.resources.max_fuel).map_err(|error| {
                molten_wasm_policy_core::witrpc::planning::build_denial_receipt(
                    molten_wasm_policy_core::witrpc::model::DenialClass::ResourceLimitDenied,
                    format!("callee fuel setup failed: {error}"),
                )
            })?;
            store.set_epoch_deadline(CALLEE_EPOCH_DEADLINE_TICKS);
            let linker = wasmtime::component::Linker::new(&self.engine);
            let instance = linker.instantiate_async(&mut store, &self.component).await.map_err(|error| {
                molten_wasm_policy_core::witrpc::planning::build_denial_receipt(
                    molten_wasm_policy_core::witrpc::model::DenialClass::InvalidProfile,
                    format!("callee instantiation failed: {error}"),
                )
            })?;
            let func = instance
                .get_typed_func::<(Vec<u8>,), (Result<Vec<u8>, String>,)>(&mut store, "invoke")
                .map_err(|error| {
                    molten_wasm_policy_core::witrpc::planning::build_denial_receipt(
                        molten_wasm_policy_core::witrpc::model::DenialClass::UnadmittedMethod,
                        format!("callee missing canonical invoke export: {error}"),
                    )
                })?;
            let (result,) = func.call_async(&mut store, (invocation.preserves_bytes,)).await.map_err(|error| {
                molten_wasm_policy_core::witrpc::planning::build_denial_receipt(
                    molten_wasm_policy_core::witrpc::model::DenialClass::ResourceLimitDenied,
                    format!("callee execution trapped: {error}"),
                )
            })?;
            let preserves_bytes = result.map_err(|guest_err| {
                molten_wasm_policy_core::witrpc::planning::build_denial_receipt(
                    molten_wasm_policy_core::witrpc::model::DenialClass::DeliveryContractDenied,
                    format!("callee returned explicit guest error: {guest_err}"),
                )
            })?;
            Ok(super::dispatcher::CalleeOutput {
                wit_wire_bytes: preserves_bytes.clone(),
                preserves_bytes,
            })
        })
    }
}
