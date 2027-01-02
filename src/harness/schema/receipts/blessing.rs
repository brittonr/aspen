#[derive(Clone, Copy)]
pub struct GoldenTraceUpdateInput<'a> {
    pub previous_report_ref: Option<&'a str>,
    pub updated_report_value: &'a preserves::IOValue,
    pub reason: &'a str,
    pub reviewer_ref: &'a str,
}

pub fn golden_trace_update_receipt_value(
    input: GoldenTraceUpdateInput<'_>,
) -> crate::failures::Result<preserves::IOValue> {
    validate_golden_trace_update_reason(input.reason)?;
    if let Some(previous_report_ref) = input.previous_report_ref {
        crate::codec::validate_content_ref(previous_report_ref)?;
    }
    crate::codec::validate_content_ref(input.reviewer_ref)?;
    let report = super::super::trace::reading::parse_report(input.updated_report_value)?;
    Ok(crate::codec::record("golden-trace-update-receipt-v1", vec![
        crate::codec::string(crate::codec::HARNESS_GOLDEN_TRACE_UPDATE_RECEIPT_SCHEMA),
        crate::codec::record("decision", vec![crate::codec::string("pass")]),
        crate::codec::record("reason", vec![crate::codec::string(input.reason)]),
        crate::codec::record("previous-report-ref", vec![crate::codec::string(
            input.previous_report_ref.unwrap_or("none"),
        )]),
        crate::codec::record("updated-report-ref", vec![crate::codec::string(&report.report_ref)]),
        crate::codec::record("suite-ref", vec![crate::codec::string(&report.suite_ref)]),
        crate::codec::record("trace-ref", vec![crate::codec::string(crate::codec::canonical_hash(
            &crate::codec::sequence(report.observations.iter().map(|observation| observation.value.clone()).collect()),
        )?)]),
        crate::codec::record("receipt-ref", vec![crate::codec::string(crate::codec::canonical_hash(
            &crate::codec::record("harness-golden-receipt-anchor", vec![
                crate::codec::string(&report.report_ref),
                crate::codec::string(&report.suite_ref),
                crate::codec::string(&report.final_state_hash),
            ]),
        )?)]),
        crate::codec::record("state-ref", vec![crate::codec::string(&report.final_state_hash)]),
        crate::codec::record("reviewer-ref", vec![crate::codec::string(input.reviewer_ref)]),
        super::super::trace::calls::hostcall_checks_value(&[
            "reviewed-update-receipt",
            "canonical-trace-ref",
            "canonical-receipt-ref",
            "canonical-state-ref",
            "reason-classification",
        ]),
    ]))
}

pub fn validate_golden_trace_update_receipt(
    value: &preserves::IOValue,
    updated_report_value: &preserves::IOValue,
) -> crate::failures::Result<()> {
    let receipt = super::super::model::fields::simple_record(value, "golden-trace-update-receipt-v1", 11)?;
    validate_golden_trace_update_header(&receipt)?;
    let report = super::super::trace::reading::parse_report(updated_report_value)?;
    validate_golden_trace_update_refs(&receipt, &report)?;
    let checks = super::super::vetting::clearance::parse_executor_preflight_checks(&receipt[10])?;
    for expected in [
        "reviewed-update-receipt",
        "canonical-trace-ref",
        "canonical-receipt-ref",
        "canonical-state-ref",
        "reason-classification",
    ] {
        super::super::vetting::clearance::require_executor_preflight_check(&checks, expected)?;
    }
    Ok(())
}

fn validate_golden_trace_update_refs(
    receipt: &preserves::Record<preserves::Value<preserves::IOValue>>,
    report: &super::super::model::Report,
) -> crate::failures::Result<()> {
    let updated_report_ref = super::super::model::fields::required_record_hash(
        &receipt[4],
        "updated-report-ref",
        crate::codec::FieldLabel("updated golden report ref"),
    )?;
    if updated_report_ref != report.report_ref {
        return Err(crate::failures::Failure::invalid_harness(
            "golden trace update report ref does not match updated report",
        ));
    }
    let suite_ref = super::super::model::fields::required_record_hash(
        &receipt[5],
        "suite-ref",
        crate::codec::FieldLabel("golden trace suite ref"),
    )?;
    if suite_ref != report.suite_ref {
        return Err(crate::failures::Failure::invalid_harness(
            "golden trace update suite ref does not match updated report",
        ));
    }
    let expected_trace_ref = crate::codec::canonical_hash(&crate::codec::sequence(
        report.observations.iter().map(|observation| observation.value.clone()).collect(),
    ))?;
    let trace_ref = super::super::model::fields::required_record_hash(
        &receipt[6],
        "trace-ref",
        crate::codec::FieldLabel("golden trace ref"),
    )?;
    if trace_ref != expected_trace_ref {
        return Err(crate::failures::Failure::invalid_harness(
            "golden trace update trace ref does not match report observations",
        ));
    }
    let expected_receipt_ref =
        crate::codec::canonical_hash(&crate::codec::record("harness-golden-receipt-anchor", vec![
            crate::codec::string(&report.report_ref),
            crate::codec::string(&report.suite_ref),
            crate::codec::string(&report.final_state_hash),
        ]))?;
    let receipt_ref = super::super::model::fields::required_record_hash(
        &receipt[7],
        "receipt-ref",
        crate::codec::FieldLabel("golden receipt ref"),
    )?;
    if receipt_ref != expected_receipt_ref {
        return Err(crate::failures::Failure::invalid_harness("golden trace update receipt ref does not match report"));
    }
    let state_ref = super::super::model::fields::required_record_hash(
        &receipt[8],
        "state-ref",
        crate::codec::FieldLabel("golden state ref"),
    )?;
    if state_ref != report.final_state_hash {
        return Err(crate::failures::Failure::invalid_harness(
            "golden trace update state ref does not match final state",
        ));
    }
    let reviewer_ref = super::super::model::fields::required_record_hash(
        &receipt[9],
        "reviewer-ref",
        crate::codec::FieldLabel("golden trace reviewer ref"),
    )?;
    crate::codec::validate_content_ref(&reviewer_ref)
}

fn validate_golden_trace_update_header(
    receipt: &preserves::Record<preserves::Value<preserves::IOValue>>,
) -> crate::failures::Result<()> {
    let schema = super::super::model::fields::required_string(&receipt[0], "golden trace update receipt schema")?;
    if schema != crate::codec::HARNESS_GOLDEN_TRACE_UPDATE_RECEIPT_SCHEMA {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "unsupported golden trace update receipt schema {schema}; expected {}",
            crate::codec::HARNESS_GOLDEN_TRACE_UPDATE_RECEIPT_SCHEMA
        )));
    }
    let decision = super::super::model::fields::required_record_string(
        &receipt[1],
        "decision",
        crate::codec::FieldLabel("golden trace update decision"),
    )?;
    if decision != "pass" {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "unsupported golden trace update decision {decision}"
        )));
    }
    let reason = super::super::model::fields::required_record_string(
        &receipt[2],
        "reason",
        crate::codec::FieldLabel("golden trace update reason"),
    )?;
    validate_golden_trace_update_reason(&reason)?;
    let previous_report_ref = super::super::model::fields::required_record_string(
        &receipt[3],
        "previous-report-ref",
        crate::codec::FieldLabel("previous golden report ref"),
    )?;
    if previous_report_ref != "none" {
        crate::codec::validate_content_ref(&previous_report_ref)?;
    }
    Ok(())
}

fn validate_golden_trace_update_reason(reason: &str) -> crate::failures::Result<()> {
    if matches!(reason, "schema-driven" | "policy-driven" | "migration-driven" | "bug-fix") {
        Ok(())
    } else {
        Err(crate::failures::Failure::invalid_harness(format!(
            "unsupported golden trace update reason {reason}; expected schema-driven, policy-driven, migration-driven, or bug-fix"
        )))
    }
}
