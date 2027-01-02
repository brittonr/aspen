use preserves::ValueImpl;

pub fn parse_executor_preflights(
    value: &preserves::IOValue,
) -> crate::failures::Result<super::super::model::observed::ExecutorPreflightsEvidence> {
    let preflights = super::super::model::fields::simple_record(value, "executor-preflights-v1", 2)?;
    let schema = super::super::model::fields::required_string(&preflights[0], "executor preflights schema")?;
    if schema != crate::codec::HARNESS_EXECUTOR_PREFLIGHTS_SCHEMA {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "unsupported executor preflights schema {schema}; expected {}",
            crate::codec::HARNESS_EXECUTOR_PREFLIGHTS_SCHEMA
        )));
    }
    let preflight_values =
        super::super::model::fields::required_sequence(&preflights[1], "executor preflight entries")?;
    let mut entries = Vec::with_capacity(preflight_values.len());
    for preflight in preflight_values.iter() {
        entries.push(parse_executor_preflight(&crate::codec::value_to_iovalue(preflight))?);
    }
    debug_assert_eq!(schema, crate::codec::HARNESS_EXECUTOR_PREFLIGHTS_SCHEMA);
    debug_assert_eq!(entries.len(), preflight_values.len());
    Ok(super::super::model::observed::ExecutorPreflightsEvidence {
        value: value.clone(),
        preflights: entries,
    })
}

fn parse_executor_preflight(
    value: &preserves::IOValue,
) -> crate::failures::Result<super::super::model::observed::ExecutorPreflightEvidence> {
    let preflight = value
        .collect_simple_record("executor-preflight-v1", None)
        .ok_or_else(|| crate::failures::Failure::invalid_harness("expected <executor-preflight-v1 ...>"))?;
    let arity = preflight.fields_iter().count();
    if arity != 8 && arity != 9 {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "expected <executor-preflight-v1 ...> with arity 8 or 9, got {arity}"
        )));
    }
    let schema = super::super::model::fields::required_string(&preflight[0], "executor preflight schema")?;
    if schema != crate::codec::RUNTIME_EXECUTOR_PREFLIGHT_SCHEMA {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "unsupported executor preflight schema {schema}; expected {}",
            crate::codec::RUNTIME_EXECUTOR_PREFLIGHT_SCHEMA
        )));
    }
    let req_str = super::super::model::fields::required_record_string;
    let actor_id = req_str(&preflight[1], "actor", crate::codec::FieldLabel("executor preflight actor"))?;
    let kind_str = req_str(&preflight[2], "kind", crate::codec::FieldLabel("executor preflight kind"))?;
    let kind = super::super::vetting::roster::parse_actor_kind(&kind_str)?;
    let artifact_ref =
        optional_executor_hash(&preflight[3], "artifact-ref", crate::codec::FieldLabel("executor artifact ref"))?;
    let sandbox_ref = super::super::model::fields::required_record_hash(
        &preflight[4],
        "sandbox-ref",
        crate::codec::FieldLabel("executor sandbox ref"),
    )?;
    let allowed_hostcalls = super::super::model::fields::required_record_string_sequence(
        &preflight[5],
        "allowed-hostcalls",
        crate::codec::FieldLabel("executor allowed hostcalls"),
    )?;
    let conformance_refs = super::super::model::fields::required_record_hash_sequence(
        &preflight[6],
        "conformance-suites",
        crate::codec::FieldLabel("executor conformance suites"),
    )?;
    let executor_receipts = if arity == 9 {
        super::super::model::fields::required_record_iovalue_sequence(
            &preflight[7],
            "executor-receipts",
            crate::codec::FieldLabel("executor receipts"),
        )?
    } else {
        Vec::new()
    };
    let checks = parse_executor_preflight_checks(&preflight[arity.saturating_sub(1)])?;
    for check in [
        "actor-kind-binding",
        "allowed-hostcall-binding",
        "no-ambient-executor-io",
    ] {
        require_executor_preflight_check(&checks, check)?;
    }
    debug_assert_eq!(schema, crate::codec::RUNTIME_EXECUTOR_PREFLIGHT_SCHEMA);
    debug_assert!(arity == 8 || arity == 9);
    Ok(super::super::model::observed::ExecutorPreflightEvidence {
        value: value.clone(),
        actor_id,
        kind,
        artifact_ref,
        sandbox_ref,
        allowed_hostcalls,
        conformance_refs,
        steel_review: parse_optional_steel_review_receipt(&executor_receipts)?,
        wasm_inspection: parse_optional_wasm_inspection_receipt(&executor_receipts)?,
        executor_receipts,
        checks,
    })
}

fn parse_optional_steel_review_receipt(
    receipts: &[preserves::IOValue],
) -> crate::failures::Result<Option<super::super::model::observed::SteelReviewReceipt>> {
    let mut parsed = None;
    for receipt in receipts {
        if receipt.collect_simple_record("steel-review-receipt-v1", None).is_some() {
            if parsed.is_some() {
                return Err(crate::failures::Failure::invalid_harness(
                    "duplicate Steel review receipt in executor preflight",
                ));
            }
            parsed = Some(parse_steel_review_receipt(receipt)?);
        }
    }
    Ok(parsed)
}

fn parse_steel_review_receipt(
    value: &preserves::IOValue,
) -> crate::failures::Result<super::super::model::observed::SteelReviewReceipt> {
    let receipt = super::super::model::fields::simple_record(value, "steel-review-receipt-v1", 6)?;
    let schema = super::super::model::fields::required_string(&receipt[0], "Steel review receipt schema")?;
    if schema != crate::codec::RUNTIME_STEEL_REVIEW_RECEIPT_SCHEMA {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "unsupported Steel review receipt schema {schema}; expected {}",
            crate::codec::RUNTIME_STEEL_REVIEW_RECEIPT_SCHEMA
        )));
    }
    let decision = super::super::model::fields::required_record_string(
        &receipt[1],
        "decision",
        crate::codec::FieldLabel("Steel review receipt decision"),
    )?;
    if decision != "pass" {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "unsupported Steel review receipt decision {decision}"
        )));
    }
    let source_ref = super::super::model::fields::required_record_hash(
        &receipt[2],
        "source-ref",
        crate::codec::FieldLabel("Steel review receipt source ref"),
    )?;
    let callable = super::super::model::fields::required_record_string(
        &receipt[3],
        "callable",
        crate::codec::FieldLabel("Steel review receipt callable"),
    )?;
    let allowed_hostcalls = super::super::model::fields::required_record_string_sequence(
        &receipt[4],
        "allowed-hostcalls",
        crate::codec::FieldLabel("Steel review receipt allowed hostcalls"),
    )?;
    let checks = parse_executor_preflight_checks(&receipt[5])?;
    require_executor_preflight_check(&checks, "source-ref-binding")?;
    require_executor_preflight_check(&checks, "reviewed-callable")?;
    require_executor_preflight_check(&checks, "allowed-hostcall-contract")?;
    require_executor_preflight_check(&checks, "no-ambient-steel-io")?;
    debug_assert_eq!(decision, "pass");
    debug_assert!(!source_ref.is_empty());
    Ok(super::super::model::observed::SteelReviewReceipt {
        value: value.clone(),
        source_ref,
        callable,
        allowed_hostcalls,
        checks,
    })
}

fn parse_optional_wasm_inspection_receipt(
    receipts: &[preserves::IOValue],
) -> crate::failures::Result<Option<super::super::model::observed::WasmInspectionReceipt>> {
    let mut parsed = None;
    for receipt in receipts {
        if receipt.collect_simple_record("wasm-inspection-receipt-v1", None).is_some() {
            if parsed.is_some() {
                return Err(crate::failures::Failure::invalid_harness(
                    "duplicate Wasm inspection receipt in executor preflight",
                ));
            }
            parsed = Some(parse_wasm_inspection_receipt(receipt)?);
        }
    }
    Ok(parsed)
}

fn parse_wasm_inspection_receipt(
    value: &preserves::IOValue,
) -> crate::failures::Result<super::super::model::observed::WasmInspectionReceipt> {
    let receipt = super::super::model::fields::simple_record(value, "wasm-inspection-receipt-v1", 8)?;
    let req_str = super::super::model::fields::required_record_string;
    let req_hash = super::super::model::fields::required_record_hash;
    let schema = super::super::model::fields::required_string(&receipt[0], "Wasm inspection receipt schema")?;
    if schema != crate::codec::RUNTIME_WASM_INSPECTION_RECEIPT_SCHEMA {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "unsupported Wasm inspection receipt schema {schema}; expected {}",
            crate::codec::RUNTIME_WASM_INSPECTION_RECEIPT_SCHEMA
        )));
    }
    let decision = req_str(&receipt[1], "decision", crate::codec::FieldLabel("Wasm inspection receipt decision"))?;
    if decision != "pass" {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "unsupported Wasm inspection receipt decision {decision}"
        )));
    }
    let module_ref =
        req_hash(&receipt[2], "module-ref", crate::codec::FieldLabel("Wasm inspection receipt module ref"))?;
    let module_kind =
        req_str(&receipt[3], "module-kind", crate::codec::FieldLabel("Wasm inspection receipt module kind"))?;
    if !matches!(module_kind.as_str(), "core-module" | "component") {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "unsupported Wasm inspection module kind {module_kind}"
        )));
    }
    let import_values = super::super::model::fields::required_record_sequence(
        &receipt[4],
        "imports",
        crate::codec::FieldLabel("Wasm inspection imports"),
    )?;
    let mut imports = Vec::with_capacity(import_values.len());
    for import_value in import_values {
        imports.push(parse_wasm_import(&crate::codec::value_to_iovalue(&import_value))?);
    }
    let wit_ref = req_hash(&receipt[5], "wit-ref", crate::codec::FieldLabel("Wasm inspection WIT ref"))?;
    let allowed_hostcalls = super::super::model::fields::required_record_string_sequence(
        &receipt[6],
        "allowed-hostcalls",
        crate::codec::FieldLabel("Wasm inspection allowed hostcalls"),
    )?;
    let checks = parse_executor_preflight_checks(&receipt[7])?;
    for check in [
        "module-ref-binding",
        "wasmparser-validated",
        "deny-by-default-wasi",
        "allowed-hostcall-contract",
        "wit-interface-binding",
    ] {
        require_executor_preflight_check(&checks, check)?;
    }
    debug_assert_eq!(decision, "pass");
    debug_assert!(!module_ref.is_empty());
    Ok(super::super::model::observed::WasmInspectionReceipt {
        value: value.clone(),
        module_ref,
        module_kind,
        imports,
        wit_ref,
        allowed_hostcalls,
        checks,
    })
}

fn parse_wasm_import(
    value: &preserves::IOValue,
) -> crate::failures::Result<super::super::model::observed::WasmImportEvidence> {
    let import = super::super::model::fields::simple_record(value, "import", 3)?;
    Ok(super::super::model::observed::WasmImportEvidence {
        module: super::super::model::fields::required_string(&import[0], "Wasm import module")?,
        name: super::super::model::fields::required_string(&import[1], "Wasm import name")?,
        kind: super::super::model::fields::required_string(&import[2], "Wasm import kind")?,
    })
}

fn optional_executor_hash(
    value: &preserves::Value<preserves::IOValue>,
    label: &str,
    field: crate::codec::FieldLabel<'_>,
) -> crate::failures::Result<Option<String>> {
    let value = crate::codec::value_to_iovalue(value);
    let record = super::super::model::fields::simple_record(&value, label, 1)?;
    let parsed = super::super::model::fields::optional_request_string(&record[0], field.0)?;
    if let Some(hash) = parsed.as_deref() {
        super::super::model::fields::required_hash(&crate::codec::string(hash), field.0)?;
    }
    Ok(parsed)
}

pub(in super::super) fn parse_executor_preflight_checks(
    value: &preserves::Value<preserves::IOValue>,
) -> crate::failures::Result<Vec<String>> {
    crate::codec::parse_pass_checks(value, "checks", crate::codec::FieldLabel("executor preflight"))
}

pub(in super::super) fn require_executor_preflight_check(
    checks: &[String],
    expected: &str,
) -> crate::failures::Result<()> {
    crate::codec::require_check_name(checks, expected, crate::codec::FieldLabel("executor preflight"))
}
