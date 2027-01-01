use super::*;

pub(super) type PreservesValue = preserves::IOValue;
pub(super) type ExternalKind = wasmparser::ExternalKind;
pub(super) type Parser = wasmparser::Parser;
pub(super) type Payload<'a> = wasmparser::Payload<'a>;
pub(super) type Caller<'a, T> = wasmtime::Caller<'a, T>;
pub(super) type Config = wasmtime::Config;
pub(super) type Engine = wasmtime::Engine;
pub(super) type Linker<T> = wasmtime::Linker<T>;
pub(super) type Memory = wasmtime::Memory;
pub(super) type Module = wasmtime::Module;
pub(super) type Store<T> = wasmtime::Store<T>;
pub(super) type StoreLimits = wasmtime::StoreLimits;
pub(super) type StoreLimitsBuilder = wasmtime::StoreLimitsBuilder;

pub(super) type AdmissionRequest = super::super::core::AdmissionRequest;
pub(super) type CoreStep = super::super::core::CoreStep;
pub(super) type ActorConfig = super::super::schema::ActorExecutorConfig;
pub(super) type ActorMode = super::super::schema::ActorKind;
pub(super) type Suite = super::super::schema::Suite;
pub(super) type AbiReceipt = super::super::schema::WasmAbiReceiptInput;
pub(super) type ExecReceipt<'a> = super::super::schema::WasmExecutionReceiptInput<'a>;
pub(super) type ModuleConfig = super::super::schema::WasmExecutorConfig;
pub(super) type MoltenError = crate::failures::Failure;
pub(super) type Result<T> = crate::failures::Result<T>;

pub(super) fn validate_bound_request(hostcall_request: &PreservesValue, operation: &str) -> Result<()> {
    super::super::schema::validate_hostcall_effect_binding_request(hostcall_request, operation)
}

pub(super) fn execution_receipt_value(input: ExecReceipt<'_>) -> PreservesValue {
    super::super::schema::wasm_execution_receipt_value(input)
}

pub(super) fn export_name(operation: &str) -> String {
    super::super::schema::wasm_executor_export_name(operation)
}

pub(super) fn module_bytes(config: &ModuleConfig) -> Result<Vec<u8>> {
    super::super::schema::wasm_module_bytes(config)
}

pub(super) fn module_ref(config: &ModuleConfig) -> Result<String> {
    super::super::schema::wasm_module_ref(config)
}

pub(super) fn canonical_bytes(value: &PreservesValue) -> Result<Vec<u8>> {
    crate::codec::canonical_bytes(value)
}

pub(super) fn canonical_hash(value: &PreservesValue) -> Result<String> {
    crate::codec::canonical_hash(value)
}

pub(super) fn parse_canonical_bytes(bytes: &[u8]) -> Result<PreservesValue> {
    crate::codec::parse_canonical_bytes(bytes)
}

pub(super) const WASM_FUEL_LIMIT: u64 = 10_000;
pub(super) const WASM_MEMORY_LIMIT_BYTES: usize = 64 * 1024;
pub(super) const WASM_TABLE_ELEMENT_LIMIT: usize = 1024;
pub(super) const WASM_ABI_MAX_INPUT_BYTES: usize = 8 * 1024;
pub(super) const WASM_ABI_MAX_OUTPUT_BYTES: usize = 8 * 1024;
pub(super) const WASM_ABI_MAX_HOSTCALL_BYTES: usize = 8 * 1024;
pub(super) const WASM_ABI_HOSTCALL_RESPONSE_PTR: usize = 8 * 1024;
pub(super) const WASM_MAX_EXPORTS: usize = 1024;

const _: () = assert!(WASM_MAX_EXPORTS <= 16_384);

#[derive(Debug)]
pub(super) struct WasmExecutionState {
    pub(super) hostcalls: Vec<String>,
    pub(super) denied_hostcall: Option<String>,
    pub(super) limits: StoreLimits,
}

pub struct WasmActorStepInput<'a> {
    pub suite: &'a Suite,
    pub step: &'a CoreStep,
    pub sequence: u64,
    pub step_ref: &'a str,
    pub actor_input: &'a PreservesValue,
    pub hostcall_request: &'a PreservesValue,
    pub hostcall_decision: &'a PreservesValue,
}

pub fn execute_wasm_actor_step(input: &WasmActorStepInput<'_>) -> Result<Option<PreservesValue>> {
    let Some(prepared) = prepare(input)? else {
        return Ok(None);
    };
    let compiled = compile(prepared.actor_id, &prepared.bytes)?;
    let mut linker = Linker::new(&compiled.engine);
    let decision_bytes = canonical_bytes(input.hostcall_decision)?;
    link_imports(&mut linker, LinkInput {
        actor_id: prepared.actor_id,
        operation: &prepared.operation,
        allowed: &prepared.allowed,
        has_preserves_abi: prepared.has_preserves_abi,
        decision_bytes: &decision_bytes,
    })?;
    let mut store = new_store(&compiled.engine, prepared.actor_id)?;
    let instance = linker.instantiate(&mut store, &compiled.module).map_err(|error| {
        MoltenError::invalid_harness(format!(
            "Wasm executor instantiation failed for actor {}; only declared molten:hostcall imports are linked and WASI is unavailable: {error}",
            prepared.actor_id
        ))
    })?;

    let call_result = if prepared.has_preserves_abi {
        execute_preserves_abi(prepared.actor_id, &instance, &mut store, &prepared.export, input.actor_input).map(Some)
    } else {
        instance
            .get_typed_func::<(), ()>(&mut store, &prepared.export)
            .map_err(|error| {
                MoltenError::invalid_harness(format!(
                    "Wasm executor actor {} missing required export {} for hostcall operation {}: {error}",
                    prepared.actor_id, prepared.export, prepared.operation
                ))
            })?
            .call(&mut store, ())
            .map(|()| None)
            .map_err(|error| {
                MoltenError::invalid_harness(format!(
                    "Wasm executor actor {} export {} trapped while requesting hostcall {}: {error}",
                    prepared.actor_id, prepared.export, prepared.operation
                ))
            })
    };
    if let Some(denied) = store.data().denied_hostcall.as_deref() {
        return Err(MoltenError::invalid_harness(format!(
            "Wasm executor actor {} hostcall {denied} was denied before dispatch: step {} ({}) admits exactly one {} call",
            prepared.actor_id, input.sequence, input.step_ref, prepared.operation
        )));
    }
    let abi_receipt = call_result?;

    let fuel_remaining = store.get_fuel().map_err(|error| {
        MoltenError::invalid_harness(format!(
            "Wasm executor fuel readback failed for actor {}: {error}",
            prepared.actor_id
        ))
    })?;
    let hostcalls = store.data().hostcalls.clone();
    require_single_call(&hostcalls, &prepared, input.sequence, input.step_ref)?;

    Ok(Some(execution_receipt_value(ExecReceipt {
        actor_id: prepared.actor_id,
        module_ref: &prepared.module_ref,
        export: &prepared.export,
        operation: &prepared.operation,
        hostcalls: &hostcalls,
        fuel_limit: WASM_FUEL_LIMIT,
        fuel_remaining,
        memory_limit_bytes: WASM_MEMORY_LIMIT_BYTES as u64,
        abi: abi_receipt,
    })))
}

pub(super) struct Prepared<'a> {
    pub(super) actor_id: &'a str,
    pub(super) operation: String,
    pub(super) export: String,
    pub(super) bytes: Vec<u8>,
    pub(super) allowed: Vec<String>,
    pub(super) has_preserves_abi: bool,
    pub(super) module_ref: String,
}

pub(super) struct Compiled {
    pub(super) engine: Engine,
    pub(super) module: Module,
}

pub(super) struct LinkInput<'a> {
    pub(super) actor_id: &'a str,
    pub(super) operation: &'a str,
    pub(super) allowed: &'a [String],
    pub(super) has_preserves_abi: bool,
    pub(super) decision_bytes: &'a [u8],
}

pub(super) fn prepare<'a>(input: &WasmActorStepInput<'a>) -> Result<Option<Prepared<'a>>> {
    let actor_id = input.step.primary_actor();
    let Some(actor) = input.suite.actors.iter().find(|actor| actor.id == actor_id) else {
        return Err(MoltenError::invalid_harness(format!("actor {actor_id} missing from executor registry")));
    };
    if actor.kind != ActorMode::Wasm {
        return Ok(None);
    }
    let Some(ActorConfig::Wasm(config)) = actor.executor.as_ref() else {
        return Err(MoltenError::invalid_harness(format!(
            "wasm actor {actor_id} missing Wasm executor preflight fixture"
        )));
    };

    let operation = AdmissionRequest::from_step(input.step).action.as_str().to_string();
    validate_bound_request(input.hostcall_request, &operation)?;
    let export = export_name(&operation);
    let bytes = module_bytes(config)?;
    let has_preserves_abi = module_exports(&bytes)?
        .iter()
        .any(|(name, kind)| name == "molten_alloc" && *kind == ExternalKind::Func);
    let module_ref = module_ref(config)?;

    Ok(Some(Prepared {
        actor_id,
        operation,
        export,
        bytes,
        allowed: config.allowed_hostcalls.clone(),
        has_preserves_abi,
        module_ref,
    }))
}

pub(super) fn compile(actor_id: &str, bytes: &[u8]) -> Result<Compiled> {
    crate::wasm_component::classify_for_profile(crate::wasm_component::RequestedExecutionProfile::LegacyCoreV1, bytes)
        .map_err(|error| {
            MoltenError::invalid_harness(format!(
                "Wasm executor artifact profile mismatch for actor {actor_id}: {error}"
            ))
        })?;
    let mut engine_config = Config::new();
    engine_config.consume_fuel(true);
    // Deterministic playback: NaN results take one canonical bit pattern
    // instead of whatever the host FPU produces.
    engine_config.cranelift_nan_canonicalization(true);
    let engine = Engine::new(&engine_config).map_err(|error| {
        MoltenError::invalid_harness(format!("Wasm executor engine creation failed for actor {actor_id}: {error}"))
    })?;
    let module = Module::from_binary(&engine, bytes).map_err(|error| {
        MoltenError::invalid_harness(format!(
            "Wasm executor module for actor {actor_id} failed Wasmtime compilation; core-module execution is required and components remain fail-closed: {error}"
        ))
    })?;
    Ok(Compiled { engine, module })
}

pub(super) fn link_imports(linker: &mut Linker<WasmExecutionState>, input: LinkInput<'_>) -> Result<()> {
    if input.decision_bytes.len() > WASM_ABI_MAX_HOSTCALL_BYTES {
        return Err(MoltenError::invalid_harness(format!(
            "Wasm executor hostcall decision bytes for actor {} exceed molten.wasm.abi.v1 limit",
            input.actor_id
        )));
    }
    let base_operation = input.operation.to_string();
    let base_response_bytes = input.has_preserves_abi.then(|| input.decision_bytes.to_vec());
    for hostcall in input.allowed {
        let captured_hostcall = hostcall.clone();
        let operation = base_operation.clone();
        if let Some(response_bytes) = base_response_bytes.clone() {
            linker
                .func_wrap(
                    "molten:hostcall",
                    hostcall,
                    move |mut caller: Caller<'_, WasmExecutionState>, ptr: i32, len: i32| -> wasmtime::Result<i64> {
                        admit_single_hostcall(caller.data_mut(), &operation, &captured_hostcall)?;
                        validate_hostcall_preserves_bytes(&mut caller, ptr, len)?;
                        write_hostcall_response_bytes(&mut caller, &response_bytes)?;
                        Ok(((WASM_ABI_HOSTCALL_RESPONSE_PTR as u64) << 32 | response_bytes.len() as u64) as i64)
                    },
                )
                .map_err(|error| {
                    MoltenError::invalid_harness(format!(
                        "Wasm executor hostcall linker setup failed for actor {}: {error}",
                        input.actor_id
                    ))
                })?;
        } else {
            linker
                .func_wrap(
                    "molten:hostcall",
                    hostcall,
                    move |mut caller: Caller<'_, WasmExecutionState>| -> wasmtime::Result<()> {
                        admit_single_hostcall(caller.data_mut(), &operation, &captured_hostcall)
                    },
                )
                .map_err(|error| {
                    MoltenError::invalid_harness(format!(
                        "Wasm executor hostcall linker setup failed for actor {}: {error}",
                        input.actor_id
                    ))
                })?;
        }
    }
    Ok(())
}
