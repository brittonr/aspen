pub struct SteelExecutionReceiptInput<'a> {
    pub actor_id: &'a str,
    pub source_ref: &'a str,
    pub callable: &'a str,
    pub operation: &'a str,
    pub input_ref: &'a str,
    pub output_ref: &'a str,
    pub hostcalls: &'a [String],
    pub resource_limits: SteelResourceReceiptInput,
}

pub struct SteelResourceReceiptInput {
    pub fuel_budget: u64,
    pub fuel_remaining: u64,
    pub source_bytes: u64,
    pub input_bytes: u64,
    pub output_bytes: u64,
    pub hostcall_budget: u64,
    pub hostcall_count: u64,
}

pub fn steel_execution_receipt_value(input: SteelExecutionReceiptInput<'_>) -> preserves::IOValue {
    crate::codec::record("steel-execution-receipt-v1", vec![
        crate::codec::string(crate::codec::RUNTIME_STEEL_EXECUTION_RECEIPT_SCHEMA),
        crate::codec::record("actor", vec![crate::codec::string(input.actor_id)]),
        crate::codec::record("source-ref", vec![crate::codec::string(input.source_ref)]),
        crate::codec::record("callable", vec![crate::codec::string(input.callable)]),
        crate::codec::record("operation", vec![crate::codec::string(input.operation)]),
        crate::codec::record("input-ref", vec![crate::codec::string(input.input_ref)]),
        crate::codec::record("output-ref", vec![crate::codec::string(input.output_ref)]),
        crate::codec::record("hostcalls", vec![crate::codec::sequence(
            input.hostcalls.iter().map(|hostcall| crate::codec::string(hostcall.as_str())).collect::<Vec<_>>(),
        )]),
        crate::codec::record("resources", vec![
            crate::codec::record("fuel", vec![
                crate::codec::u64_value(input.resource_limits.fuel_budget),
                crate::codec::u64_value(input.resource_limits.fuel_remaining),
            ]),
            crate::codec::record("source-bytes", vec![crate::codec::u64_value(input.resource_limits.source_bytes)]),
            crate::codec::record("input-bytes", vec![crate::codec::u64_value(input.resource_limits.input_bytes)]),
            crate::codec::record("output-bytes", vec![crate::codec::u64_value(input.resource_limits.output_bytes)]),
            crate::codec::record("hostcalls", vec![
                crate::codec::u64_value(input.resource_limits.hostcall_budget),
                crate::codec::u64_value(input.resource_limits.hostcall_count),
            ]),
        ]),
        super::super::trace::calls::hostcall_checks_value(&[
            "steel-vm-executed",
            "reviewed-callable-binding",
            "canonical-preserves-input",
            "canonical-preserves-output",
            "no-ambient-steel-io",
            "hostcall-envelope-binding",
            "effect-manifest-bound",
            "effect-request-admitted",
            "declared-effect-id-required",
            "resource-bounded",
            "fuel-bounded",
            "hostcall-count-bounded",
            "io-bytes-bounded",
        ]),
    ])
}

pub struct WasmExecutionReceiptInput<'a> {
    pub actor_id: &'a str,
    pub module_ref: &'a str,
    pub export: &'a str,
    pub operation: &'a str,
    pub hostcalls: &'a [String],
    pub fuel_budget: u64,
    pub fuel_remaining: u64,
    pub memory_limit_bytes: u64,
    pub abi: Option<WasmAbiReceiptInput>,
}

pub struct WasmAbiReceiptInput {
    pub input_ref: String,
    pub output_ref: String,
    pub output_bytes: u64,
}

pub fn wasm_execution_receipt_value(input: WasmExecutionReceiptInput<'_>) -> preserves::IOValue {
    let mut checks = vec![
        "wasmtime-instantiated",
        "no-wasi",
        "fuel-bounded",
        "memory-bounded",
        "hostcall-envelope-binding",
        "effect-manifest-bound",
        "effect-request-admitted",
        "declared-effect-id-required",
    ];
    let mut fields = vec![
        crate::codec::string(crate::codec::RUNTIME_WASM_EXECUTION_RECEIPT_SCHEMA),
        crate::codec::record("actor", vec![crate::codec::string(input.actor_id)]),
        crate::codec::record("module-ref", vec![crate::codec::string(input.module_ref)]),
        crate::codec::record("export", vec![crate::codec::string(input.export)]),
        crate::codec::record("operation", vec![crate::codec::string(input.operation)]),
        crate::codec::record("hostcalls", vec![crate::codec::sequence(
            input.hostcalls.iter().map(|hostcall| crate::codec::string(hostcall.as_str())).collect::<Vec<_>>(),
        )]),
        crate::codec::record("fuel", vec![
            crate::codec::u64_value(input.fuel_budget),
            crate::codec::u64_value(input.fuel_remaining),
        ]),
        crate::codec::record("memory-limit", vec![crate::codec::u64_value(input.memory_limit_bytes)]),
    ];
    if let Some(abi) = input.abi {
        checks.extend([
            "preserves-abi-v1",
            "canonical-preserves-input",
            "canonical-preserves-output",
            "guest-memory-bounds",
        ]);
        fields.extend([
            crate::codec::record("abi", vec![crate::codec::string(crate::codec::RUNTIME_WASM_ABI_SCHEMA)]),
            crate::codec::record("input-ref", vec![crate::codec::string(&abi.input_ref)]),
            crate::codec::record("output-ref", vec![crate::codec::string(&abi.output_ref)]),
            crate::codec::record("output-bytes", vec![crate::codec::u64_value(abi.output_bytes)]),
        ]);
    }
    fields.push(super::super::trace::calls::hostcall_checks_value(&checks));
    debug_assert!(fields.len() == 9 || fields.len() == 13);
    debug_assert!(input.fuel_remaining <= input.fuel_budget);
    crate::codec::record("wasm-execution-receipt-v1", fields)
}
