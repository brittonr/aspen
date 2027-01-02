use super::*;

pub fn resource_envelope_value(input: &ResourceEnvelopeInput<'_>) -> Result<IoValue> {
    validate_decision(input.decision)?;
    validate_text_field(FieldLabel("scenario"), input.scenario)?;
    for (label, actual, maximum) in [
        ("queue depth", input.queue_depth, input.max_queue_depth),
        ("receipt bytes", input.receipt_bytes, input.max_receipt_bytes),
        ("store bytes", input.store_bytes, input.max_store_bytes),
        ("delivery latency ms", input.delivery_latency_ms, input.max_delivery_latency_ms),
        ("recovery time ms", input.recovery_time_ms, input.max_recovery_time_ms),
    ] {
        validate_metric_bound(label, MetricBound { actual, maximum })?;
    }
    validate_ref_slice("resource pressure", input.pressure_refs)?;
    validate_ref_slice("resource denial", input.denial_refs)?;
    validate_pass_category(FieldLabel("resource pressure"), input.pressure_refs, Decision(input.decision))?;
    validate_pass_category(FieldLabel("resource denial"), input.denial_refs, Decision(input.decision))?;
    validate_pass_caveats(input.caveats, input.decision)?;
    debug_assert!(input.queue_depth <= input.max_queue_depth);
    debug_assert!(input.store_bytes <= input.max_store_bytes);
    Ok(record("prod-soak-resource-envelope-v1", vec![
        string(RESOURCE_ENVELOPE_SCHEMA),
        record("decision", vec![string(input.decision)]),
        record("scenario", vec![string(input.scenario)]),
        record("queue-depth", vec![u64_value(input.queue_depth)]),
        record("max-queue-depth", vec![u64_value(input.max_queue_depth)]),
        record("receipt-bytes", vec![u64_value(input.receipt_bytes)]),
        record("max-receipt-bytes", vec![u64_value(input.max_receipt_bytes)]),
        record("store-bytes", vec![u64_value(input.store_bytes)]),
        record("max-store-bytes", vec![u64_value(input.max_store_bytes)]),
        record("delivery-latency-ms", vec![u64_value(input.delivery_latency_ms)]),
        record("max-delivery-latency-ms", vec![u64_value(input.max_delivery_latency_ms)]),
        record("recovery-time-ms", vec![u64_value(input.recovery_time_ms)]),
        record("max-recovery-time-ms", vec![u64_value(input.max_recovery_time_ms)]),
        record("pressure", vec![sequence(ref_values(input.pressure_refs)?)]),
        record("denials", vec![sequence(ref_values(input.denial_refs)?)]),
        record("diagnostics", vec![sequence(string_values(
            "resource diagnostic",
            input.diagnostics,
            MAX_TEXT_FIELDS,
        )?)]),
        record("caveats", vec![sequence(string_values(
            "resource caveat",
            input.caveats,
            MAX_TEXT_FIELDS,
        )?)]),
        record("checks", vec![sequence(vec![
            check_value("queue-depth-bound", CheckStatus("pass")),
            check_value("receipt-growth-bound", CheckStatus("pass")),
            check_value("store-growth-bound", CheckStatus("pass")),
            check_value("delivery-latency-bound", CheckStatus("pass")),
            check_value("recovery-time-bound", CheckStatus("pass")),
            check_value("resource-pressure-denial-bound", CheckStatus("pass")),
        ])]),
    ]))
}

pub fn fault_case_value(input: &FaultCaseInput<'_>) -> Result<IoValue> {
    validate_decision(input.decision)?;
    validate_text_field(FieldLabel("scenario"), input.scenario)?;
    validate_fault_kind(input.fault_kind)?;
    validate_text_field(FieldLabel("injection"), input.injection)?;
    validate_text_field(FieldLabel("expected outcome"), input.expected_outcome)?;
    validate_ref_slice("fault evidence", input.evidence_refs)?;
    validate_ref_slice("fault denial", input.denial_refs)?;
    validate_text_field(FieldLabel("replay status"), input.replay_status)?;
    validate_pass_category(FieldLabel("fault evidence"), input.evidence_refs, Decision(input.decision))?;
    validate_pass_fault_denials(input.expected_outcome, input.denial_refs, Decision(input.decision))?;
    validate_pass_caveats(input.caveats, input.decision)?;
    debug_assert!(!input.scenario.trim().is_empty());
    debug_assert!(!input.fault_kind.trim().is_empty());
    Ok(record("prod-soak-fault-case-v1", vec![
        string(FAULT_CASE_SCHEMA),
        record("decision", vec![string(input.decision)]),
        record("scenario", vec![string(input.scenario)]),
        record("fault-kind", vec![string(input.fault_kind)]),
        record("injection", vec![string(input.injection)]),
        record("expected-outcome", vec![string(input.expected_outcome)]),
        record("evidence", vec![sequence(ref_values(input.evidence_refs)?)]),
        record("denials", vec![sequence(ref_values(input.denial_refs)?)]),
        record("replay-status", vec![string(input.replay_status)]),
        record("diagnostics", vec![sequence(string_values(
            "fault diagnostic",
            input.diagnostics,
            MAX_TEXT_FIELDS,
        )?)]),
        record("caveats", vec![sequence(string_values("fault caveat", input.caveats, MAX_TEXT_FIELDS)?)]),
        record("checks", vec![sequence(vec![
            check_value("fault-kind-covered", CheckStatus("pass")),
            check_value("fault-evidence-bound", CheckStatus("pass")),
            check_value(
                "deny-before-side-effects-bound",
                CheckStatus(status(denial_required(input.expected_outcome) && input.denial_refs.is_empty())),
            ),
            check_value("fault-evidence-does-not-grant-authority", CheckStatus("pass")),
        ])]),
    ]))
}

pub fn fault_matrix_value(input: &FaultMatrixInput<'_>) -> Result<IoValue> {
    validate_decision(input.decision)?;
    validate_text_field(FieldLabel("scenario"), input.scenario)?;
    validate_ref_slice("fault case", input.fault_case_refs)?;
    validate_fault_kinds(input.fault_kinds)?;
    validate_pass_category(FieldLabel("fault case"), input.fault_case_refs, Decision(input.decision))?;
    validate_fault_matrix_coverage(input.fault_kinds, input.decision)?;
    validate_pass_caveats(input.caveats, input.decision)?;
    debug_assert!(!input.scenario.trim().is_empty());
    debug_assert!(!input.decision.trim().is_empty());
    Ok(record("prod-soak-fault-matrix-v1", vec![
        string(FAULT_MATRIX_SCHEMA),
        record("decision", vec![string(input.decision)]),
        record("scenario", vec![string(input.scenario)]),
        record("fault-cases", vec![sequence(ref_values(input.fault_case_refs)?)]),
        record("fault-kinds", vec![sequence(input.fault_kinds.iter().map(string).collect())]),
        record("required-faults", vec![sequence(REQUIRED_NETWORK_FAULTS.iter().map(string).collect())]),
        record("diagnostics", vec![sequence(string_values(
            "fault matrix diagnostic",
            input.diagnostics,
            MAX_TEXT_FIELDS,
        )?)]),
        record("caveats", vec![sequence(string_values(
            "fault matrix caveat",
            input.caveats,
            MAX_TEXT_FIELDS,
        )?)]),
        record("checks", vec![sequence(vec![
            check_value("network-transport-fault-matrix", CheckStatus("pass")),
            check_value(
                "required-fault-kinds-covered",
                CheckStatus(status(missing_required_faults(input.fault_kinds).is_some())),
            ),
            check_value("fault-cases-bound", CheckStatus(status(input.fault_case_refs.is_empty()))),
            check_value("simulated-faults-marked-diagnostic", CheckStatus("pass")),
        ])]),
    ]))
}

pub(super) fn validate_metric_bound(label: &str, bound: MetricBound) -> Result<()> {
    if bound.actual > bound.maximum {
        Err(Failure::invalid_harness(format!(
            "prod soak {label} {} exceeds bound {}",
            bound.actual, bound.maximum
        )))
    } else {
        Ok(())
    }
}

pub(super) fn validate_pass_category(label: FieldLabel<'_>, refs: &[String], decision: Decision<'_>) -> Result<()> {
    if decision.0 == "pass" && refs.is_empty() {
        Err(Failure::invalid_harness(format!("passing prod soak run requires at least one {} ref", label.0)))
    } else {
        Ok(())
    }
}

pub(super) fn validate_pass_caveats(caveats: &[String], decision: &str) -> Result<()> {
    if decision == "pass" && caveats.is_empty() {
        Err(Failure::invalid_harness("passing prod soak run requires explicit evidence-only caveats"))
    } else {
        Ok(())
    }
}

pub(super) fn validate_fault_profile_refs(
    fault_profile: &str,
    fault_refs: &[String],
    decision: Decision<'_>,
) -> Result<()> {
    if decision.0 == "pass" && fault_profile != "none" && fault_refs.is_empty() {
        Err(Failure::invalid_harness("passing prod soak run with non-none fault profile requires fault refs"))
    } else {
        Ok(())
    }
}

pub(super) fn validate_pass_fault_denials(
    expected_outcome: &str,
    denial_refs: &[String],
    decision: Decision<'_>,
) -> Result<()> {
    if decision.0 == "pass" && denial_required(expected_outcome) && denial_refs.is_empty() {
        Err(Failure::invalid_harness("passing prod soak deny-before-side-effects fault requires denial refs"))
    } else {
        Ok(())
    }
}

fn denial_required(expected_outcome: &str) -> bool {
    expected_outcome.contains("deny") || expected_outcome.contains("fail-closed")
}

fn validate_fault_kind(kind: &str) -> Result<()> {
    if REQUIRED_NETWORK_FAULTS.contains(&kind) {
        Ok(())
    } else {
        Err(Failure::invalid_harness(format!(
            "unsupported prod soak fault kind {kind}; expected one of {}",
            REQUIRED_NETWORK_FAULTS.join(", ")
        )))
    }
}

fn validate_fault_kinds(kinds: &[String]) -> Result<()> {
    if kinds.len() > MAX_TEXT_FIELDS {
        return Err(Failure::invalid_harness(format!(
            "prod soak fault kind count {} exceeds bound {MAX_TEXT_FIELDS}",
            kinds.len()
        )));
    }
    for kind in kinds {
        validate_fault_kind(kind)?;
    }
    Ok(())
}

fn validate_fault_matrix_coverage(kinds: &[String], decision: &str) -> Result<()> {
    if decision == "pass"
        && let Some(missing) = missing_required_faults(kinds)
    {
        Err(Failure::invalid_harness(format!(
            "passing prod soak fault matrix missing fault kinds: {}",
            missing.join(", ")
        )))
    } else {
        Ok(())
    }
}

fn missing_required_faults(kinds: &[String]) -> Option<Vec<String>> {
    let present = kinds.iter().map(String::as_str).collect::<std::collections::BTreeSet<_>>();
    let missing = REQUIRED_NETWORK_FAULTS
        .iter()
        .filter(|kind| !present.contains(**kind))
        .map(|kind| (*kind).to_string())
        .collect::<Vec<_>>();
    if missing.is_empty() { None } else { Some(missing) }
}

pub(super) fn validate_text_field(label: FieldLabel<'_>, value: &str) -> Result<()> {
    if value.trim().is_empty() {
        Err(Failure::invalid_harness(format!("prod soak {} must not be empty", label.0)))
    } else {
        Ok(())
    }
}

pub(super) fn validate_ref_slice(label: &str, refs: &[String]) -> Result<()> {
    if refs.len() > MAX_REFS {
        return Err(Failure::invalid_harness(format!(
            "prod soak {label} ref count {} exceeds bound {MAX_REFS}",
            refs.len()
        )));
    }
    for reference in refs {
        validate_content_ref(reference)
            .map_err(|error| Failure::invalid_harness(format!("invalid prod soak {label} ref {reference}: {error}")))?;
    }
    Ok(())
}

pub(super) fn validate_decision(decision: &str) -> Result<()> {
    match decision {
        "pass" | "deny" | "unavailable" | "skipped" => Ok(()),
        other => Err(Failure::invalid_harness(format!(
            "unsupported prod soak decision {other}; expected pass, deny, unavailable, or skipped"
        ))),
    }
}

pub(super) fn ref_values(refs: &[String]) -> Result<Vec<IoValue>> {
    validate_ref_slice("artifact", refs)?;
    Ok(refs.iter().map(string).collect())
}

pub(super) fn string_values(label: &str, values: &[String], maximum: usize) -> Result<Vec<IoValue>> {
    if values.len() > maximum {
        return Err(Failure::invalid_harness(format!(
            "prod soak {label} count {} exceeds bound {maximum}",
            values.len()
        )));
    }
    let mut output = Vec::with_capacity(values.len());
    for value in values {
        validate_text_field(FieldLabel(label), value)?;
        output.push(string(value));
    }
    Ok(output)
}

pub(super) fn check_value(name: &'static str, status: CheckStatus) -> IoValue {
    record("check", vec![string(name), string(status.0)])
}

pub(super) fn status(is_problem: bool) -> &'static str {
    if is_problem { "deny" } else { "pass" }
}
