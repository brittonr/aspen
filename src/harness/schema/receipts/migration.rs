pub fn upgrade_replay_receipt_value(
    old_report_value: &preserves::IOValue,
    new_report_value: &preserves::IOValue,
    migration_receipt_ref: Option<&str>,
    compatibility_diagnostic_ref: Option<&str>,
) -> crate::failures::Result<preserves::IOValue> {
    let old_report = super::super::trace::reading::parse_report(old_report_value)?;
    let new_report = super::super::trace::reading::parse_report(new_report_value)?;
    let old_trace_ref = report_trace_ref(&old_report)?;
    let new_trace_ref = report_trace_ref(&new_report)?;
    let is_stable_replay = old_trace_ref == new_trace_ref && old_report.final_state_hash == new_report.final_state_hash;
    if let Some(migration_receipt_ref) = migration_receipt_ref {
        crate::codec::validate_content_ref(migration_receipt_ref)?;
    }
    if let Some(compatibility_diagnostic_ref) = compatibility_diagnostic_ref {
        crate::codec::validate_content_ref(compatibility_diagnostic_ref)?;
    }
    if !is_stable_replay && migration_receipt_ref.is_none() && compatibility_diagnostic_ref.is_none() {
        return Err(crate::failures::Failure::invalid_harness(
            "upgrade replay trace drift requires migration receipt or compatibility diagnostic",
        ));
    }
    let outcome = if is_stable_replay {
        "stable"
    } else if migration_receipt_ref.is_some() {
        "migrated"
    } else {
        "diagnosed"
    };
    debug_assert!(!old_trace_ref.is_empty());
    debug_assert!(!new_trace_ref.is_empty());
    Ok(crate::codec::record("upgrade-replay-receipt-v1", vec![
        crate::codec::string(crate::codec::HARNESS_UPGRADE_REPLAY_RECEIPT_SCHEMA),
        crate::codec::record("decision", vec![crate::codec::string("pass")]),
        crate::codec::record("outcome", vec![crate::codec::string(outcome)]),
        crate::codec::record("old-report-ref", vec![crate::codec::string(&old_report.report_ref)]),
        crate::codec::record("new-report-ref", vec![crate::codec::string(&new_report.report_ref)]),
        crate::codec::record("old-trace-ref", vec![crate::codec::string(&old_trace_ref)]),
        crate::codec::record("new-trace-ref", vec![crate::codec::string(&new_trace_ref)]),
        crate::codec::record("old-state-ref", vec![crate::codec::string(&old_report.final_state_hash)]),
        crate::codec::record("new-state-ref", vec![crate::codec::string(&new_report.final_state_hash)]),
        crate::codec::record("migration-receipt-ref", vec![crate::codec::string(
            migration_receipt_ref.unwrap_or("none"),
        )]),
        crate::codec::record("compatibility-diagnostic-ref", vec![crate::codec::string(
            compatibility_diagnostic_ref.unwrap_or("none"),
        )]),
        super::super::trace::calls::hostcall_checks_value(&[
            "old-report-bound",
            "new-report-bound",
            "canonical-trace-compare",
            "state-hash-compare",
            "drift-explained",
        ]),
    ]))
}

pub fn validate_upgrade_replay_receipt(
    value: &preserves::IOValue,
    old_report_value: &preserves::IOValue,
    new_report_value: &preserves::IOValue,
) -> crate::failures::Result<()> {
    let receipt = super::super::model::fields::simple_record(value, "upgrade-replay-receipt-v1", 12)?;
    let outcome = require_upgrade_replay_header(&receipt)?;
    let old_report = super::super::trace::reading::parse_report(old_report_value)?;
    let new_report = super::super::trace::reading::parse_report(new_report_value)?;
    let (old_trace_ref, new_trace_ref) = require_upgrade_replay_report_refs(&receipt, &old_report, &new_report)?;
    let migration_receipt_ref = super::super::model::fields::required_record_string(
        &receipt[9],
        "migration-receipt-ref",
        crate::codec::FieldLabel("migration receipt ref"),
    )?;
    let compatibility_diagnostic_ref = super::super::model::fields::required_record_string(
        &receipt[10],
        "compatibility-diagnostic-ref",
        crate::codec::FieldLabel("compatibility diagnostic ref"),
    )?;
    let is_stable_replay = old_trace_ref == new_trace_ref && old_report.final_state_hash == new_report.final_state_hash;
    require_upgrade_replay_drift_evidence(DriftEvidence {
        outcome: &outcome,
        migration_receipt_ref: &migration_receipt_ref,
        compatibility_diagnostic_ref: &compatibility_diagnostic_ref,
        is_stable_replay,
    })?;
    debug_assert!(!old_trace_ref.is_empty());
    debug_assert!(!new_trace_ref.is_empty());
    require_upgrade_replay_checks(&receipt[11])
}

fn require_upgrade_replay_header(
    receipt: &preserves::Record<preserves::Value<preserves::IOValue>>,
) -> crate::failures::Result<String> {
    let schema = super::super::model::fields::required_string(&receipt[0], "upgrade replay receipt schema")?;
    if schema != crate::codec::HARNESS_UPGRADE_REPLAY_RECEIPT_SCHEMA {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "unsupported upgrade replay receipt schema {schema}; expected {}",
            crate::codec::HARNESS_UPGRADE_REPLAY_RECEIPT_SCHEMA
        )));
    }
    let decision = super::super::model::fields::required_record_string(
        &receipt[1],
        "decision",
        crate::codec::FieldLabel("upgrade replay decision"),
    )?;
    if decision != "pass" {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "unsupported upgrade replay decision {decision}"
        )));
    }
    let outcome = super::super::model::fields::required_record_string(
        &receipt[2],
        "outcome",
        crate::codec::FieldLabel("upgrade replay outcome"),
    )?;
    if !matches!(outcome.as_str(), "stable" | "migrated" | "diagnosed") {
        return Err(crate::failures::Failure::invalid_harness(format!("unsupported upgrade replay outcome {outcome}")));
    }
    debug_assert_eq!(decision, "pass");
    debug_assert_eq!(schema, crate::codec::HARNESS_UPGRADE_REPLAY_RECEIPT_SCHEMA);
    Ok(outcome)
}

fn require_upgrade_replay_report_refs(
    receipt: &preserves::Record<preserves::Value<preserves::IOValue>>,
    old_report: &super::super::model::Report,
    new_report: &super::super::model::Report,
) -> crate::failures::Result<(String, String)> {
    if super::super::model::fields::required_record_hash(
        &receipt[3],
        "old-report-ref",
        crate::codec::FieldLabel("old upgrade report ref"),
    )? != old_report.report_ref
    {
        return Err(crate::failures::Failure::invalid_harness("upgrade replay old report ref mismatch"));
    }
    if super::super::model::fields::required_record_hash(
        &receipt[4],
        "new-report-ref",
        crate::codec::FieldLabel("new upgrade report ref"),
    )? != new_report.report_ref
    {
        return Err(crate::failures::Failure::invalid_harness("upgrade replay new report ref mismatch"));
    }
    let old_trace_ref = report_trace_ref(old_report)?;
    let new_trace_ref = report_trace_ref(new_report)?;
    if super::super::model::fields::required_record_hash(
        &receipt[5],
        "old-trace-ref",
        crate::codec::FieldLabel("old upgrade trace ref"),
    )? != old_trace_ref
    {
        return Err(crate::failures::Failure::invalid_harness("upgrade replay old trace ref mismatch"));
    }
    if super::super::model::fields::required_record_hash(
        &receipt[6],
        "new-trace-ref",
        crate::codec::FieldLabel("new upgrade trace ref"),
    )? != new_trace_ref
    {
        return Err(crate::failures::Failure::invalid_harness("upgrade replay new trace ref mismatch"));
    }
    if super::super::model::fields::required_record_hash(
        &receipt[7],
        "old-state-ref",
        crate::codec::FieldLabel("old upgrade state ref"),
    )? != old_report.final_state_hash
    {
        return Err(crate::failures::Failure::invalid_harness("upgrade replay old state ref mismatch"));
    }
    if super::super::model::fields::required_record_hash(
        &receipt[8],
        "new-state-ref",
        crate::codec::FieldLabel("new upgrade state ref"),
    )? != new_report.final_state_hash
    {
        return Err(crate::failures::Failure::invalid_harness("upgrade replay new state ref mismatch"));
    }
    debug_assert!(!old_trace_ref.is_empty());
    debug_assert!(!new_trace_ref.is_empty());
    Ok((old_trace_ref, new_trace_ref))
}

struct DriftEvidence<'a> {
    outcome: &'a str,
    migration_receipt_ref: &'a str,
    compatibility_diagnostic_ref: &'a str,
    is_stable_replay: bool,
}

fn require_upgrade_replay_drift_evidence(evidence: DriftEvidence<'_>) -> crate::failures::Result<()> {
    let DriftEvidence {
        outcome,
        migration_receipt_ref,
        compatibility_diagnostic_ref,
        is_stable_replay,
    } = evidence;
    if migration_receipt_ref != "none" {
        crate::codec::validate_content_ref(migration_receipt_ref)?;
    }
    if compatibility_diagnostic_ref != "none" {
        crate::codec::validate_content_ref(compatibility_diagnostic_ref)?;
    }
    if !is_stable_replay && migration_receipt_ref == "none" && compatibility_diagnostic_ref == "none" {
        return Err(crate::failures::Failure::invalid_harness(
            "upgrade replay trace drift requires migration receipt or compatibility diagnostic",
        ));
    }
    let expected_outcome = if is_stable_replay {
        "stable"
    } else if migration_receipt_ref != "none" {
        "migrated"
    } else {
        "diagnosed"
    };
    if outcome != expected_outcome {
        return Err(crate::failures::Failure::invalid_harness("upgrade replay outcome does not match drift evidence"));
    }
    debug_assert_eq!(outcome, expected_outcome);
    debug_assert!(!outcome.is_empty());
    Ok(())
}

fn require_upgrade_replay_checks(checks_value: &preserves::Value<preserves::IOValue>) -> crate::failures::Result<()> {
    let checks = super::super::vetting::clearance::parse_executor_preflight_checks(checks_value)?;
    for expected in [
        "old-report-bound",
        "new-report-bound",
        "canonical-trace-compare",
        "state-hash-compare",
        "drift-explained",
    ] {
        super::super::vetting::clearance::require_executor_preflight_check(&checks, expected)?;
    }
    Ok(())
}

pub(in super::super) fn report_trace_ref(report: &super::super::model::Report) -> crate::failures::Result<String> {
    crate::codec::canonical_hash(&crate::codec::sequence(
        report.observations.iter().map(|observation| observation.value.clone()).collect(),
    ))
}
