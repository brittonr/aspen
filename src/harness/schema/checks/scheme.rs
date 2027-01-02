use preserves::ValueImpl;

pub(in super::super) fn validate_steel_execution_evidence(
    suite: &super::super::model::Suite,
    step: &crate::testbed::nucleus::CoreStep,
    position: usize,
    decision: &crate::engine::GateDecision,
    runtime_events: &[preserves::IOValue],
) -> crate::failures::Result<()> {
    let actor = step.primary_actor();
    let decl = super::super::model::intake::actor_decl_for_primary_actor(suite, actor)?;
    if decl.kind != super::super::model::ActorKind::Steel {
        return Ok(());
    }
    if !decision.is_allowed() {
        if runtime_events.iter().any(|event| {
            super::super::trace::tape::event_boundary(event)
                == super::super::model::observed::EventBoundary::SteelExecution
        }) {
            return Err(crate::failures::Failure::invalid_harness(format!(
                "denied Steel step at observation {position} must not carry Steel execution evidence"
            )));
        }
        return Ok(());
    }
    let Some(receipt) = runtime_events.first() else {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "missing Steel execution evidence at observation {position}"
        )));
    };
    debug_assert!(decision.is_allowed());
    debug_assert_eq!(decl.kind, super::super::model::ActorKind::Steel);
    validate_steel_execution_receipt(decl, step, position, receipt)
}

fn steel_config(
    actor: &super::super::model::ActorDecl,
) -> crate::failures::Result<&super::super::model::SteelExecutorConfig> {
    let super::super::model::ActorExecutorConfig::Steel(config) = actor.executor.as_ref().ok_or_else(|| {
        crate::failures::Failure::invalid_harness(format!("Steel actor {} missing Steel executor config", actor.id))
    })?
    else {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "Steel actor {} has non-Steel executor config",
            actor.id
        )));
    };
    Ok(config)
}

fn validate_steel_execution_receipt(
    actor: &super::super::model::ActorDecl,
    step: &crate::testbed::nucleus::CoreStep,
    position: usize,
    value: &preserves::IOValue,
) -> crate::failures::Result<()> {
    let receipt_value = value
        .collect_simple_record("steel-execution-receipt-v1", None)
        .ok_or_else(|| crate::failures::Failure::invalid_harness("expected <steel-execution-receipt-v1 ...>"))?;
    let arity = receipt_value.fields_iter().count();
    if arity != 9 && arity != 10 {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "expected <steel-execution-receipt-v1 ...> with arity 9 or 10, got {arity}"
        )));
    }
    let receipt = &receipt_value;
    validate_steel_receipt_identity(actor, receipt, position)?;
    let operation = crate::testbed::nucleus::GateRequest::from_step(step).action.as_str().to_string();
    let receipt_operation = super::super::model::fields::required_record_string(
        &receipt[4],
        "operation",
        crate::codec::FieldLabel("Steel execution operation"),
    )?;
    if receipt_operation != operation {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "Steel execution operation mismatch for actor {} at observation {position}",
            actor.id
        )));
    }
    super::super::model::fields::required_record_hash(
        &receipt[5],
        "input-ref",
        crate::codec::FieldLabel("Steel execution input ref"),
    )?;
    super::super::model::fields::required_record_hash(
        &receipt[6],
        "output-ref",
        crate::codec::FieldLabel("Steel execution output ref"),
    )?;
    let hostcalls = super::super::model::fields::required_record_string_sequence(
        &receipt[7],
        "hostcalls",
        crate::codec::FieldLabel("Steel execution hostcalls"),
    )?;
    if hostcalls != vec![operation] {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "Steel execution hostcalls mismatch for actor {} at observation {position}",
            actor.id
        )));
    }
    let checks_index = steel_execution_checks_index(receipt, arity)?;
    let checks = super::super::vetting::clearance::parse_executor_preflight_checks(&receipt[checks_index])?;
    debug_assert_eq!(hostcalls.len(), 1);
    debug_assert!(checks_index < arity);
    require_steel_execution_checks(&checks, arity)
}

fn validate_steel_receipt_identity(
    actor: &super::super::model::ActorDecl,
    receipt: &preserves::Record<preserves::Value<preserves::IOValue>>,
    position: usize,
) -> crate::failures::Result<()> {
    let schema = super::super::model::fields::required_string(&receipt[0], "Steel execution receipt schema")?;
    if schema != crate::codec::RUNTIME_STEEL_EXECUTION_RECEIPT_SCHEMA {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "unsupported Steel execution receipt schema {schema}; expected {}",
            crate::codec::RUNTIME_STEEL_EXECUTION_RECEIPT_SCHEMA
        )));
    }
    let actor_id = super::super::model::fields::required_record_string(
        &receipt[1],
        "actor",
        crate::codec::FieldLabel("Steel execution actor"),
    )?;
    if actor_id != actor.id {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "Steel execution actor mismatch at observation {position}: got {actor_id}, expected {}",
            actor.id
        )));
    }
    let config = steel_config(actor)?;
    let source_ref = super::super::model::fields::required_record_hash(
        &receipt[2],
        "source-ref",
        crate::codec::FieldLabel("Steel execution source ref"),
    )?;
    if source_ref != super::super::executors::sources::steel_source_ref(config)? {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "Steel execution source ref mismatch for actor {} at observation {position}",
            actor.id
        )));
    }
    let callable = super::super::model::fields::required_record_string(
        &receipt[3],
        "callable",
        crate::codec::FieldLabel("Steel execution callable"),
    )?;
    if callable != config.callable {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "Steel execution callable mismatch for actor {} at observation {position}",
            actor.id
        )));
    }
    debug_assert_eq!(actor_id, actor.id);
    debug_assert_eq!(callable, config.callable);
    Ok(())
}

fn steel_execution_checks_index(
    receipt: &preserves::Record<preserves::Value<preserves::IOValue>>,
    arity: usize,
) -> crate::failures::Result<usize> {
    if arity == 10 {
        validate_steel_execution_resources(&receipt[8])?;
        Ok(9)
    } else {
        Ok(8)
    }
}

fn validate_steel_execution_resources(value: &preserves::Value<preserves::IOValue>) -> crate::failures::Result<()> {
    let resources_value = crate::codec::value_to_iovalue(value);
    let resources = super::super::model::fields::simple_record(&resources_value, "resources", 5)?;
    let fuel_value = crate::codec::value_to_iovalue(&resources[0]);
    let fuel = super::super::model::fields::simple_record(&fuel_value, "fuel", 2)?;
    let fuel_budget = super::super::model::fields::required_u64(&fuel[0], "Steel execution fuel limit")?;
    let fuel_remaining = super::super::model::fields::required_u64(&fuel[1], "Steel execution fuel remaining")?;
    if fuel_remaining > fuel_budget {
        return Err(crate::failures::Failure::invalid_harness("Steel execution remaining fuel exceeds limit"));
    }
    super::super::model::fields::required_record_u64(
        &resources[1],
        "source-bytes",
        crate::codec::FieldLabel("Steel execution source byte count"),
    )?;
    super::super::model::fields::required_record_u64(
        &resources[2],
        "input-bytes",
        crate::codec::FieldLabel("Steel execution input byte count"),
    )?;
    super::super::model::fields::required_record_u64(
        &resources[3],
        "output-bytes",
        crate::codec::FieldLabel("Steel execution output byte count"),
    )?;
    let hostcalls_value = crate::codec::value_to_iovalue(&resources[4]);
    let hostcalls_record = super::super::model::fields::simple_record(&hostcalls_value, "hostcalls", 2)?;
    let hostcall_budget =
        super::super::model::fields::required_u64(&hostcalls_record[0], "Steel execution hostcall limit")?;
    let hostcall_count =
        super::super::model::fields::required_u64(&hostcalls_record[1], "Steel execution hostcall count")?;
    if hostcall_count > hostcall_budget {
        return Err(crate::failures::Failure::invalid_harness("Steel execution hostcall count exceeds limit"));
    }
    debug_assert!(fuel_remaining <= fuel_budget);
    debug_assert!(hostcall_count <= hostcall_budget);
    Ok(())
}

fn require_steel_execution_checks(checks: &[String], arity: usize) -> crate::failures::Result<()> {
    super::super::vetting::clearance::require_executor_preflight_check(checks, "steel-vm-executed")?;
    super::super::vetting::clearance::require_executor_preflight_check(checks, "reviewed-callable-binding")?;
    super::super::vetting::clearance::require_executor_preflight_check(checks, "canonical-preserves-input")?;
    super::super::vetting::clearance::require_executor_preflight_check(checks, "canonical-preserves-output")?;
    super::super::vetting::clearance::require_executor_preflight_check(checks, "no-ambient-steel-io")?;
    super::super::vetting::clearance::require_executor_preflight_check(checks, "hostcall-envelope-binding")?;
    if arity == 10 {
        super::super::vetting::clearance::require_executor_preflight_check(checks, "resource-bounded")?;
        super::super::vetting::clearance::require_executor_preflight_check(checks, "fuel-bounded")?;
        super::super::vetting::clearance::require_executor_preflight_check(checks, "hostcall-count-bounded")?;
        super::super::vetting::clearance::require_executor_preflight_check(checks, "io-bytes-bounded")?;
    }
    Ok(())
}
