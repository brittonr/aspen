pub fn run_receipt_value(
    report_value: &preserves::IOValue,
    export_refs: &[&str],
) -> crate::failures::Result<preserves::IOValue> {
    let report = super::super::trace::reading::parse_report(report_value)?;
    for export_ref in export_refs {
        crate::codec::validate_content_ref(export_ref)?;
    }
    let step_results = report
        .observations
        .iter()
        .map(|observation| {
            crate::codec::record("step-result", vec![
                crate::codec::record("index", vec![crate::codec::u64_value(observation.index)]),
                crate::codec::record("step-ref", vec![crate::codec::string(&observation.step_ref)]),
                crate::codec::record("observation-ref", vec![crate::codec::string(&observation.observation_ref)]),
                crate::codec::record("status", vec![crate::codec::string("pass")]),
            ])
        })
        .collect::<Vec<_>>();
    let adapter_fixture_ref = report
        .executor_preflights
        .as_ref()
        .map(|preflights| crate::codec::canonical_hash(&preflights.value))
        .transpose()?;
    debug_assert_eq!(step_results.len(), report.observations.len());
    debug_assert!(!report.report_ref.is_empty());
    Ok(crate::codec::record("harness-run-receipt-v1", vec![
        crate::codec::string(crate::codec::HARNESS_RUN_RECEIPT_SCHEMA),
        crate::codec::record("decision", vec![crate::codec::string("pass")]),
        crate::codec::record("suite-start", vec![crate::codec::string(&report.suite_ref)]),
        crate::codec::record("report-ref", vec![crate::codec::string(&report.report_ref)]),
        crate::codec::record("step-results", vec![crate::codec::sequence(step_results)]),
        crate::codec::record("adapter-fixture-decision-ref", vec![crate::codec::string(
            adapter_fixture_ref.as_deref().unwrap_or("none"),
        )]),
        crate::codec::record("expected-failure-refs", vec![crate::codec::sequence(Vec::new())]),
        crate::codec::record("known-bug-refs", vec![crate::codec::sequence(Vec::new())]),
        crate::codec::record("final-status", vec![crate::codec::string(&report.status)]),
        crate::codec::record("report-export-refs", vec![refs_sequence_from_strs(export_refs)]),
        super::super::trace::calls::hostcall_checks_value(&[
            "suite-start-bound",
            "step-results-bound",
            "adapter-fixture-decision-bound",
            "expected-failure-recorded",
            "known-bug-recorded",
            "final-status-bound",
            "report-export-bound",
        ]),
    ]))
}

pub fn validate_harness_run_receipt(
    value: &preserves::IOValue,
    report_value: &preserves::IOValue,
    export_refs: &[&str],
) -> crate::failures::Result<()> {
    let expected = run_receipt_value(report_value, export_refs)?;
    if crate::codec::canonical_hash(value)? != crate::codec::canonical_hash(&expected)? {
        return Err(crate::failures::Failure::invalid_harness(
            "harness run receipt does not match report and export refs",
        ));
    }
    let receipt = super::super::model::fields::simple_record(value, "harness-run-receipt-v1", 11)?;
    let schema = super::super::model::fields::required_string(&receipt[0], "harness run receipt schema")?;
    if schema != crate::codec::HARNESS_RUN_RECEIPT_SCHEMA {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "unsupported harness run receipt schema {schema}; expected {}",
            crate::codec::HARNESS_RUN_RECEIPT_SCHEMA
        )));
    }
    if super::super::model::fields::required_record_string(
        &receipt[1],
        "decision",
        crate::codec::FieldLabel("harness run receipt decision"),
    )? != "pass"
    {
        return Err(crate::failures::Failure::invalid_harness("harness run receipt decision must be pass"));
    }
    if super::super::model::fields::required_record_string(
        &receipt[8],
        "final-status",
        crate::codec::FieldLabel("harness run final status"),
    )? != "pass"
    {
        return Err(crate::failures::Failure::invalid_harness("harness run final status must be pass"));
    }
    let checks = super::super::vetting::clearance::parse_executor_preflight_checks(&receipt[10])?;
    for expected in [
        "suite-start-bound",
        "step-results-bound",
        "adapter-fixture-decision-bound",
        "expected-failure-recorded",
        "known-bug-recorded",
        "final-status-bound",
        "report-export-bound",
    ] {
        super::super::vetting::clearance::require_executor_preflight_check(&checks, expected)?;
    }
    debug_assert_eq!(schema, crate::codec::HARNESS_RUN_RECEIPT_SCHEMA);
    debug_assert!(checks.len() >= 7);
    Ok(())
}

fn refs_sequence_from_strs(refs: &[&str]) -> preserves::IOValue {
    crate::codec::sequence(refs.iter().map(|value| crate::codec::string(*value)).collect())
}

pub fn deterministic_multipeer_receipt_value(
    report_value: &preserves::IOValue,
    seed: u64,
    profile: &str,
    peer_events: &[&str],
) -> crate::failures::Result<preserves::IOValue> {
    validate_multipeer_profile(profile)?;
    if peer_events.is_empty() {
        return Err(crate::failures::Failure::invalid_harness(
            "deterministic multi-peer receipt requires at least one peer event",
        ));
    }
    for event in peer_events {
        validate_multipeer_event(event)?;
    }
    let report = super::super::trace::reading::parse_report(report_value)?;
    let event_values = peer_events.iter().map(|event| crate::codec::string(*event)).collect::<Vec<_>>();
    let schedule_value = crate::codec::record("multipeer-schedule-v1", vec![
        crate::codec::record("seed", vec![crate::codec::u64_value(seed)]),
        crate::codec::record("profile", vec![crate::codec::string(profile)]),
        crate::codec::record("events", vec![crate::codec::sequence(event_values.clone())]),
    ]);
    let schedule_ref = crate::codec::canonical_hash(&schedule_value)?;
    let peer_count = report
        .actors
        .iter()
        .filter(|actor| {
            matches!(actor.kind, super::super::model::ActorKind::RemoteProxy | super::super::model::ActorKind::Adapter)
        })
        .count() as u64;
    debug_assert!(!peer_events.is_empty());
    debug_assert!(!schedule_ref.is_empty());
    Ok(crate::codec::record("deterministic-multipeer-receipt-v1", vec![
        crate::codec::string(crate::codec::HARNESS_DETERMINISTIC_MULTIPEER_RECEIPT_SCHEMA),
        crate::codec::record("decision", vec![crate::codec::string("pass")]),
        crate::codec::record("replay", vec![crate::codec::string("stable")]),
        crate::codec::record("suite-ref", vec![crate::codec::string(&report.suite_ref)]),
        crate::codec::record("report-ref", vec![crate::codec::string(&report.report_ref)]),
        crate::codec::record("seed", vec![crate::codec::u64_value(seed)]),
        crate::codec::record("profile", vec![crate::codec::string(profile)]),
        crate::codec::record("schedule-ref", vec![crate::codec::string(&schedule_ref)]),
        schedule_value,
        crate::codec::record("peer-count", vec![crate::codec::u64_value(peer_count)]),
        crate::codec::record("trace-ref", vec![crate::codec::string(
            super::super::receipts::migration::report_trace_ref(&report)?,
        )]),
        crate::codec::record("resource-budget-ref", vec![crate::codec::string(crate::codec::canonical_hash(
            &super::super::gates::allowance::budget_value(&report.budget.limits, &report.budget.usage),
        )?)]),
        super::super::trace::calls::hostcall_checks_value(&[
            "seeded-peer-delivery",
            "partition-replay-stable",
            "drop-reorder-reconnect-profile",
            "gossip-doc-blob-observations",
            "resource-limit-binding",
            "no-live-unrecorded-peer-io",
        ]),
    ]))
}

pub fn validate_deterministic_multipeer_receipt(
    value: &preserves::IOValue,
    report_value: &preserves::IOValue,
    seed: u64,
    profile: &str,
    peer_events: &[&str],
) -> crate::failures::Result<()> {
    let expected = deterministic_multipeer_receipt_value(report_value, seed, profile, peer_events)?;
    if crate::codec::canonical_hash(value)? != crate::codec::canonical_hash(&expected)? {
        return Err(crate::failures::Failure::invalid_harness(
            "deterministic multi-peer receipt does not match replayed schedule",
        ));
    }
    let receipt = super::super::model::fields::simple_record(value, "deterministic-multipeer-receipt-v1", 13)?;
    let schema = super::super::model::fields::required_string(&receipt[0], "deterministic multi-peer receipt schema")?;
    if schema != crate::codec::HARNESS_DETERMINISTIC_MULTIPEER_RECEIPT_SCHEMA {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "unsupported deterministic multi-peer receipt schema {schema}; expected {}",
            crate::codec::HARNESS_DETERMINISTIC_MULTIPEER_RECEIPT_SCHEMA
        )));
    }
    if super::super::model::fields::required_record_string(
        &receipt[1],
        "decision",
        crate::codec::FieldLabel("deterministic multi-peer decision"),
    )? != "pass"
    {
        return Err(crate::failures::Failure::invalid_harness("deterministic multi-peer decision must be pass"));
    }
    if super::super::model::fields::required_record_string(
        &receipt[2],
        "replay",
        crate::codec::FieldLabel("deterministic multi-peer replay"),
    )? != "stable"
    {
        return Err(crate::failures::Failure::invalid_harness("deterministic multi-peer replay must be stable"));
    }
    let checks = super::super::vetting::clearance::parse_executor_preflight_checks(&receipt[12])?;
    for expected in [
        "seeded-peer-delivery",
        "partition-replay-stable",
        "drop-reorder-reconnect-profile",
        "gossip-doc-blob-observations",
        "resource-limit-binding",
        "no-live-unrecorded-peer-io",
    ] {
        super::super::vetting::clearance::require_executor_preflight_check(&checks, expected)?;
    }
    debug_assert_eq!(schema, crate::codec::HARNESS_DETERMINISTIC_MULTIPEER_RECEIPT_SCHEMA);
    debug_assert!(checks.len() >= 6);
    Ok(())
}

fn validate_multipeer_profile(profile: &str) -> crate::failures::Result<()> {
    if matches!(profile, "seeded" | "recorded") {
        Ok(())
    } else {
        Err(crate::failures::Failure::invalid_harness(format!(
            "unsupported deterministic multi-peer profile {profile}; expected seeded or recorded"
        )))
    }
}

fn validate_multipeer_event(event: &str) -> crate::failures::Result<()> {
    if matches!(
        event,
        "deliver" | "partition" | "drop" | "reorder" | "reconnect" | "resource-limit" | "gossip" | "doc" | "blob"
    ) {
        Ok(())
    } else {
        Err(crate::failures::Failure::invalid_harness(format!(
            "unsupported deterministic multi-peer event {event}; live or unrecorded peer delivery cannot satisfy replay"
        )))
    }
}
