use preserves::ValueImpl;

pub fn boundary_coverage_value(report_value: &preserves::IOValue) -> crate::failures::Result<preserves::IOValue> {
    let report = super::super::trace::reading::parse_report(report_value)?;
    let suite = super::super::model::intake::parse_suite(&report.suite_value)?;
    let mut coverage = Vec::new();
    push_boundary_coverage(
        &mut coverage,
        "envelope-routes",
        suite.steps.iter().any(|step| matches!(step, crate::testbed::nucleus::CoreStep::Send { .. })),
    );
    push_boundary_coverage(
        &mut coverage,
        "dataspace-semantics",
        suite.steps.iter().any(|step| {
            matches!(
                step,
                crate::testbed::nucleus::CoreStep::Observe { .. }
                    | crate::testbed::nucleus::CoreStep::Assert { .. }
                    | crate::testbed::nucleus::CoreStep::Retract { .. }
            )
        }),
    );
    push_boundary_coverage(
        &mut coverage,
        "policy-gates",
        report.policy_gate.is_some() && report.capability_gate.is_some(),
    );
    push_boundary_coverage(&mut coverage, "policy-denials", report_has_denied_admission(&report)?);
    push_boundary_coverage(&mut coverage, "effects", !report.effect_log.is_empty());
    push_boundary_coverage(
        &mut coverage,
        "receipts",
        report.policy_gate.is_some() && report.capability_gate.is_some() && report.budget_gate.is_some(),
    );
    push_boundary_coverage(&mut coverage, "traces", !report.observations.is_empty());
    push_boundary_coverage(&mut coverage, "storage-paths", false);
    push_boundary_coverage(&mut coverage, "resources", report.budget_gate.is_some());
    push_boundary_coverage(
        &mut coverage,
        "replay-branches",
        matches!(report.replay_status.as_str(), "deterministic" | "replay" | "record"),
    );
    push_boundary_coverage(
        &mut coverage,
        "adapters",
        report.actors.iter().any(|actor| !matches!(actor.kind, super::super::model::ActorKind::Native)),
    );
    push_boundary_coverage(
        &mut coverage,
        "confidentiality-paths",
        report_value_contains_label(report_value, "redaction-gate-v1"),
    );

    let unexercised = unexercised_boundaries(&coverage);
    debug_assert_eq!(coverage.len(), 12);
    debug_assert!(unexercised.len() <= coverage.len());

    Ok(crate::codec::record("harness-boundary-coverage-v1", vec![
        crate::codec::string("molten.harness.boundary-coverage.v1"),
        crate::codec::record("report-ref", vec![crate::codec::string(&report.report_ref)]),
        crate::codec::record("suite-ref", vec![crate::codec::string(&report.suite_ref)]),
        crate::codec::sequence(coverage),
        crate::codec::record("unexercised", vec![crate::codec::sequence(unexercised)]),
    ]))
}

fn unexercised_boundaries(coverage: &[preserves::IOValue]) -> Vec<preserves::IOValue> {
    coverage
        .iter()
        .filter_map(|value| {
            let fields = value.collect_simple_record("boundary", Some(2))?;
            let name = super::super::model::fields::required_string(&fields[0], "coverage boundary name").ok()?;
            let status = super::super::model::fields::required_string(&fields[1], "coverage boundary status").ok()?;
            (status == "unexercised").then_some(crate::codec::string(name))
        })
        .collect()
}

fn push_boundary_coverage(out: &mut impl crate::bounded::VecSink<preserves::IOValue>, name: &str, exercised: bool) {
    out.push_item(crate::codec::record("boundary", vec![
        crate::codec::string(name),
        crate::codec::string(if exercised { "exercised" } else { "unexercised" }),
    ]));
}

fn report_has_denied_admission(report: &super::super::model::Report) -> crate::failures::Result<bool> {
    for observation in &report.observations {
        for event in &observation.events {
            if event.collect_simple_record("admission-decision-v1", None).is_some()
                && !super::super::audit::vetting::parse_admission_decision_event(event)?.decision.is_allowed()
            {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

fn report_value_contains_label(value: &preserves::IOValue, label: &str) -> bool {
    crate::codec::to_text(value).is_ok_and(|text| text.contains(label))
}
