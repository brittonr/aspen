use preserves::ValueImpl;

const WASM_ABI_MAX_OUTPUT_BYTES_FOR_VALIDATION: u64 = 8 * 1024;

pub(in super::super) struct WasmExecutionEvidenceInput<'a> {
    pub(in super::super) suite: &'a super::super::model::Suite,
    pub(in super::super) step: &'a crate::testbed::nucleus::CoreStep,
    pub(in super::super) position: usize,
    pub(in super::super) decision: &'a crate::engine::GateDecision,
    pub(in super::super) actor_input: &'a preserves::IOValue,
    pub(in super::super) runtime_events: &'a [preserves::IOValue],
}

pub(in super::super) fn validate_wasm_execution_evidence(
    input: &WasmExecutionEvidenceInput<'_>,
) -> crate::failures::Result<()> {
    let actor = input.step.primary_actor();
    let decl = super::super::model::intake::actor_decl_for_primary_actor(input.suite, actor)?;
    if decl.kind != super::super::model::ActorKind::Wasm {
        return Ok(());
    }
    if !input.decision.is_allowed() {
        if input.runtime_events.iter().any(|event| {
            super::super::trace::tape::event_boundary(event)
                == super::super::model::observed::EventBoundary::WasmExecution
        }) {
            return Err(crate::failures::Failure::invalid_harness(format!(
                "denied Wasm step at observation {} must not carry Wasm execution evidence",
                input.position
            )));
        }
        return Ok(());
    }
    let Some(receipt) = input.runtime_events.first() else {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "missing Wasm execution evidence at observation {}",
            input.position
        )));
    };
    debug_assert!(input.decision.is_allowed());
    debug_assert_eq!(decl.kind, super::super::model::ActorKind::Wasm);
    validate_wasm_execution_receipt(decl, input, receipt)
}

fn validate_wasm_execution_receipt(
    actor: &super::super::model::ActorDecl,
    input: &WasmExecutionEvidenceInput<'_>,
    value: &preserves::IOValue,
) -> crate::failures::Result<()> {
    let receipt_value = value
        .collect_simple_record("wasm-execution-receipt-v1", None)
        .ok_or_else(|| crate::failures::Failure::invalid_harness("expected <wasm-execution-receipt-v1 ...>"))?;
    let arity = receipt_value.fields_iter().count();
    if arity != 9 && arity != 13 {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "expected <wasm-execution-receipt-v1 ...> with arity 9 or 13, got {arity}"
        )));
    }
    validate_wasm_receipt_identity(actor, input.position, &receipt_value)?;
    validate_wasm_receipt_operation(actor, input.step, input.position, &receipt_value)?;
    let checks_index = wasm_execution_checks_index(actor, input, &receipt_value, arity)?;
    let checks = super::super::vetting::clearance::parse_executor_preflight_checks(&receipt_value[checks_index])?;
    require_wasm_execution_checks(&checks, arity)
}

fn validate_wasm_receipt_identity(
    actor: &super::super::model::ActorDecl,
    position: usize,
    receipt: &preserves::Record<preserves::Value<preserves::IOValue>>,
) -> crate::failures::Result<()> {
    let schema = super::super::model::fields::required_string(&receipt[0], "Wasm execution receipt schema")?;
    if schema != crate::codec::RUNTIME_WASM_EXECUTION_RECEIPT_SCHEMA {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "unsupported Wasm execution receipt schema {schema}; expected {}",
            crate::codec::RUNTIME_WASM_EXECUTION_RECEIPT_SCHEMA
        )));
    }
    let actor_id = super::super::model::fields::required_record_string(
        &receipt[1],
        "actor",
        crate::codec::FieldLabel("Wasm execution actor"),
    )?;
    if actor_id != actor.id {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "Wasm execution actor mismatch at observation {position}: got {actor_id}, expected {}",
            actor.id
        )));
    }
    let super::super::model::ActorExecutorConfig::Wasm(config) = actor.executor.as_ref().ok_or_else(|| {
        crate::failures::Failure::invalid_harness(format!("Wasm actor {} missing Wasm executor config", actor.id))
    })?
    else {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "Wasm actor {} has non-Wasm executor config",
            actor.id
        )));
    };
    let module_ref = super::super::model::fields::required_record_hash(
        &receipt[2],
        "module-ref",
        crate::codec::FieldLabel("Wasm execution module ref"),
    )?;
    if module_ref != super::super::executors::introspect::wasm_module_ref(config)? {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "Wasm execution module ref mismatch for actor {} at observation {position}",
            actor.id
        )));
    }
    debug_assert_eq!(actor_id, actor.id);
    debug_assert_eq!(schema, crate::codec::RUNTIME_WASM_EXECUTION_RECEIPT_SCHEMA);
    Ok(())
}

fn validate_wasm_receipt_operation(
    actor: &super::super::model::ActorDecl,
    step: &crate::testbed::nucleus::CoreStep,
    position: usize,
    receipt: &preserves::Record<preserves::Value<preserves::IOValue>>,
) -> crate::failures::Result<()> {
    let operation = crate::testbed::nucleus::GateRequest::from_step(step).action.as_str().to_string();
    let expected_export = super::super::executors::introspect::wasm_executor_export_name(&operation);
    let export = super::super::model::fields::required_record_string(
        &receipt[3],
        "export",
        crate::codec::FieldLabel("Wasm execution export"),
    )?;
    if export != expected_export {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "Wasm execution export mismatch for actor {} at observation {position}",
            actor.id
        )));
    }
    let receipt_operation = super::super::model::fields::required_record_string(
        &receipt[4],
        "operation",
        crate::codec::FieldLabel("Wasm execution operation"),
    )?;
    if receipt_operation != operation {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "Wasm execution operation mismatch for actor {} at observation {position}",
            actor.id
        )));
    }
    let hostcalls = super::super::model::fields::required_record_string_sequence(
        &receipt[5],
        "hostcalls",
        crate::codec::FieldLabel("Wasm execution hostcalls"),
    )?;
    if hostcalls != vec![operation] {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "Wasm execution hostcalls mismatch for actor {} at observation {position}",
            actor.id
        )));
    }
    debug_assert_eq!(export, expected_export);
    debug_assert_eq!(hostcalls.len(), 1);
    Ok(())
}

fn wasm_execution_checks_index(
    actor: &super::super::model::ActorDecl,
    input: &WasmExecutionEvidenceInput<'_>,
    receipt: &preserves::Record<preserves::Value<preserves::IOValue>>,
    arity: usize,
) -> crate::failures::Result<usize> {
    validate_wasm_execution_resources(receipt)?;
    if arity == 13 {
        validate_wasm_abi_fields(actor, input.position, input.actor_input, receipt)?;
        Ok(12)
    } else {
        Ok(8)
    }
}

fn validate_wasm_execution_resources(
    receipt: &preserves::Record<preserves::Value<preserves::IOValue>>,
) -> crate::failures::Result<()> {
    let fuel_value = crate::codec::value_to_iovalue(&receipt[6]);
    let fuel = super::super::model::fields::simple_record(&fuel_value, "fuel", 2)?;
    let fuel_budget = super::super::model::fields::required_u64(&fuel[0], "Wasm execution fuel limit")?;
    let fuel_remaining = super::super::model::fields::required_u64(&fuel[1], "Wasm execution fuel remaining")?;
    if fuel_remaining > fuel_budget {
        return Err(crate::failures::Failure::invalid_harness("Wasm execution remaining fuel exceeds limit"));
    }
    let memory_value = crate::codec::value_to_iovalue(&receipt[7]);
    let memory = super::super::model::fields::simple_record(&memory_value, "memory-limit", 1)?;
    super::super::model::fields::required_u64(&memory[0], "Wasm execution memory limit")?;
    Ok(())
}

fn validate_wasm_abi_fields(
    actor: &super::super::model::ActorDecl,
    position: usize,
    actor_input: &preserves::IOValue,
    receipt: &preserves::Record<preserves::Value<preserves::IOValue>>,
) -> crate::failures::Result<()> {
    let abi = super::super::model::fields::required_record_string(
        &receipt[8],
        "abi",
        crate::codec::FieldLabel("Wasm execution ABI schema"),
    )?;
    if abi != crate::codec::RUNTIME_WASM_ABI_SCHEMA {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "unsupported Wasm execution ABI schema {abi}; expected {}",
            crate::codec::RUNTIME_WASM_ABI_SCHEMA
        )));
    }
    let input_ref = super::super::model::fields::required_record_hash(
        &receipt[9],
        "input-ref",
        crate::codec::FieldLabel("Wasm execution input ref"),
    )?;
    let expected_input_ref = crate::codec::canonical_hash(actor_input)?;
    if input_ref != expected_input_ref {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "Wasm execution input ref mismatch for actor {} at observation {position}",
            actor.id
        )));
    }
    super::super::model::fields::required_record_hash(
        &receipt[10],
        "output-ref",
        crate::codec::FieldLabel("Wasm execution output ref"),
    )?;
    let output_bytes = super::super::model::fields::required_record_u64(
        &receipt[11],
        "output-bytes",
        crate::codec::FieldLabel("Wasm execution output byte count"),
    )?;
    if output_bytes > WASM_ABI_MAX_OUTPUT_BYTES_FOR_VALIDATION {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "Wasm execution output byte count exceeds molten.wasm.abi.v1 limit for actor {} at observation {position}",
            actor.id
        )));
    }
    debug_assert_eq!(input_ref, expected_input_ref);
    debug_assert!(output_bytes <= WASM_ABI_MAX_OUTPUT_BYTES_FOR_VALIDATION);
    Ok(())
}

fn require_wasm_execution_checks(checks: &[String], arity: usize) -> crate::failures::Result<()> {
    if arity == 13 {
        super::super::vetting::clearance::require_executor_preflight_check(checks, "preserves-abi-v1")?;
        super::super::vetting::clearance::require_executor_preflight_check(checks, "canonical-preserves-input")?;
        super::super::vetting::clearance::require_executor_preflight_check(checks, "canonical-preserves-output")?;
        super::super::vetting::clearance::require_executor_preflight_check(checks, "guest-memory-bounds")?;
    }
    super::super::vetting::clearance::require_executor_preflight_check(checks, "wasmtime-instantiated")?;
    super::super::vetting::clearance::require_executor_preflight_check(checks, "no-wasi")?;
    super::super::vetting::clearance::require_executor_preflight_check(checks, "fuel-bounded")?;
    super::super::vetting::clearance::require_executor_preflight_check(checks, "memory-bounded")?;
    super::super::vetting::clearance::require_executor_preflight_check(checks, "hostcall-envelope-binding")?;
    Ok(())
}
