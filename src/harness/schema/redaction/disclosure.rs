use preserves::ValueImpl;

const FORBIDDEN_REDACTION_MARKERS: &[&str] = &[
    "secret",
    "confidential",
    "credential",
    "private",
    "encrypted-ref",
    "encrypted-ref-v1",
    "secret-ref-v1",
];

pub(in super::super) fn redaction_policy_value() -> preserves::IOValue {
    crate::codec::record("redaction-policy-v1", vec![
        crate::codec::string(crate::codec::HARNESS_REDACTION_POLICY_SCHEMA),
        crate::codec::record("mode", vec![crate::codec::string("deny-sensitive-markers")]),
        crate::codec::record("forbidden-markers", vec![crate::codec::sequence(
            FORBIDDEN_REDACTION_MARKERS.iter().map(|marker| crate::codec::string(*marker)).collect(),
        )]),
    ])
}

pub(in super::super) fn redaction_gate_value(
    report_value: &preserves::IOValue,
    report: &super::super::model::Report,
) -> crate::failures::Result<preserves::IOValue> {
    if let Some(marker) = first_sensitive_marker(report_value) {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "redaction preflight found sensitive marker {marker}; sealed pass repro bundles require explicit redaction before export"
        )));
    }
    let policy = redaction_policy_value();
    let policy_ref = crate::codec::canonical_hash(&policy)?;
    Ok(crate::codec::record("redaction-gate-v1", vec![
        crate::codec::string(crate::codec::HARNESS_REDACTION_GATE_SCHEMA),
        crate::codec::record("decision", vec![crate::codec::string("pass")]),
        crate::codec::record("policy-ref", vec![crate::codec::string(policy_ref)]),
        crate::codec::record("report-ref", vec![crate::codec::string(&report.report_ref)]),
        crate::codec::record("suite-ref", vec![crate::codec::string(&report.suite_ref)]),
        crate::codec::record("scan-root-ref", vec![crate::codec::string(crate::codec::canonical_hash(report_value)?)]),
        redaction_gate_checks_value(),
    ]))
}

fn redaction_gate_checks_value() -> preserves::IOValue {
    crate::codec::passing_checks_value(&[
        "redaction-policy",
        "canonical-report-scan",
        "no-secret-markers",
        "no-confidential-markers",
        "no-credential-markers",
        "no-private-markers",
        "no-unvalidated-encrypted-refs",
    ])
}

pub(in super::super) fn validate_redaction_evidence(
    report_value: &preserves::IOValue,
    report: &super::super::model::Report,
    policy_value: &preserves::IOValue,
    gate_value: &preserves::IOValue,
) -> crate::failures::Result<(String, String)> {
    let expected_policy = redaction_policy_value();
    let expected_policy_ref = crate::codec::canonical_hash(&expected_policy)?;
    let actual_policy_ref = crate::codec::canonical_hash(policy_value)?;
    if actual_policy_ref != expected_policy_ref || policy_value != &expected_policy {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "redaction policy evidence mismatch: policy hashes to {actual_policy_ref}, expected {expected_policy_ref}"
        )));
    }
    parse_redaction_policy(policy_value)?;
    let expected_gate = redaction_gate_value(report_value, report)?;
    let expected_gate_ref = crate::codec::canonical_hash(&expected_gate)?;
    let actual_gate_ref = crate::codec::canonical_hash(gate_value)?;
    if actual_gate_ref != expected_gate_ref || gate_value != &expected_gate {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "redaction gate evidence mismatch: gate hashes to {actual_gate_ref}, expected {expected_gate_ref}"
        )));
    }
    parse_redaction_gate(gate_value, report, &expected_policy_ref, report_value)?;
    debug_assert_eq!(actual_policy_ref, expected_policy_ref);
    debug_assert_eq!(actual_gate_ref, expected_gate_ref);
    Ok((actual_policy_ref, actual_gate_ref))
}

pub(in super::super) fn parse_redaction_policy(value: &preserves::IOValue) -> crate::failures::Result<()> {
    let policy = super::super::model::fields::simple_record(value, "redaction-policy-v1", 3)?;
    let schema = super::super::model::fields::required_string(&policy[0], "redaction policy schema")?;
    if schema != crate::codec::HARNESS_REDACTION_POLICY_SCHEMA {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "unsupported redaction policy schema {schema}; expected {}",
            crate::codec::HARNESS_REDACTION_POLICY_SCHEMA
        )));
    }
    let mode = super::super::model::fields::required_record_string(
        &policy[1],
        "mode",
        crate::codec::FieldLabel("redaction policy mode"),
    )?;
    if mode != "deny-sensitive-markers" {
        return Err(crate::failures::Failure::invalid_harness(format!("unsupported redaction policy mode {mode}")));
    }
    let markers = super::super::model::fields::required_record_sequence(
        &policy[2],
        "forbidden-markers",
        crate::codec::FieldLabel("redaction forbidden markers"),
    )?;
    let actual = markers
        .iter()
        .map(|marker| super::super::model::fields::required_string(&marker, "redaction marker"))
        .collect::<crate::failures::Result<Vec<_>>>()?;
    if actual != FORBIDDEN_REDACTION_MARKERS {
        return Err(crate::failures::Failure::invalid_harness(
            "redaction policy forbidden marker set is not canonical",
        ));
    }
    debug_assert_eq!(mode, "deny-sensitive-markers");
    debug_assert_eq!(actual.len(), FORBIDDEN_REDACTION_MARKERS.len());
    Ok(())
}

fn parse_redaction_gate(
    value: &preserves::IOValue,
    report: &super::super::model::Report,
    policy_ref: &str,
    report_value: &preserves::IOValue,
) -> crate::failures::Result<()> {
    let gate = super::super::model::fields::simple_record(value, "redaction-gate-v1", 7)?;
    let schema = super::super::model::fields::required_string(&gate[0], "redaction gate schema")?;
    if schema != crate::codec::HARNESS_REDACTION_GATE_SCHEMA {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "unsupported redaction gate schema {schema}; expected {}",
            crate::codec::HARNESS_REDACTION_GATE_SCHEMA
        )));
    }
    let decision = super::super::model::fields::required_record_string(
        &gate[1],
        "decision",
        crate::codec::FieldLabel("redaction gate decision"),
    )?;
    if decision != "pass" {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "unsupported redaction gate decision {decision}"
        )));
    }
    let req_hash = super::super::model::fields::required_record_hash;
    let actual_policy_ref = req_hash(&gate[2], "policy-ref", crate::codec::FieldLabel("redaction policy ref"))?;
    if actual_policy_ref != policy_ref {
        return Err(crate::failures::Failure::invalid_harness(
            "redaction gate policy ref does not match policy evidence",
        ));
    }
    let report_ref = req_hash(&gate[3], "report-ref", crate::codec::FieldLabel("redaction gate report ref"))?;
    if report_ref != report.report_ref {
        return Err(crate::failures::Failure::invalid_harness(
            "redaction gate report ref does not match embedded report",
        ));
    }
    let suite_ref = req_hash(&gate[4], "suite-ref", crate::codec::FieldLabel("redaction gate suite ref"))?;
    if suite_ref != report.suite_ref {
        return Err(crate::failures::Failure::invalid_harness(
            "redaction gate suite ref does not match embedded report",
        ));
    }
    let scan_root_ref = req_hash(&gate[5], "scan-root-ref", crate::codec::FieldLabel("redaction gate scan root ref"))?;
    let actual_scan_root_ref = crate::codec::canonical_hash(report_value)?;
    if scan_root_ref != actual_scan_root_ref {
        return Err(crate::failures::Failure::invalid_harness(
            "redaction gate scan root ref does not match embedded report",
        ));
    }
    let checks = crate::codec::parse_pass_checks(&gate[6], "checks", crate::codec::FieldLabel("redaction gate"))?;
    for check in [
        "redaction-policy",
        "canonical-report-scan",
        "no-secret-markers",
        "no-confidential-markers",
        "no-credential-markers",
        "no-private-markers",
        "no-unvalidated-encrypted-refs",
    ] {
        require_redaction_check(&checks, check)?;
    }
    debug_assert_eq!(decision, "pass");
    debug_assert_eq!(scan_root_ref, actual_scan_root_ref);
    Ok(())
}

pub(in super::super) fn require_redaction_check(checks: &[String], expected: &str) -> crate::failures::Result<()> {
    crate::codec::require_check_name(checks, expected, crate::codec::FieldLabel("redaction gate"))
}

pub(in super::super) fn is_sensitive_record_label(label: &str) -> bool {
    FORBIDDEN_REDACTION_MARKERS.iter().any(|marker| marker == &label)
}

fn first_sensitive_marker(value: &preserves::IOValue) -> Option<String> {
    let mut stack = vec![value.clone()];
    while let Some(current) = stack.pop() {
        if current.is_record() {
            if let Some(label) = current.label().as_symbol()
                && FORBIDDEN_REDACTION_MARKERS.iter().any(|marker| marker == &label.as_ref())
            {
                return Some(label.into_owned());
            }
            stack.push(crate::codec::value_to_iovalue(&current.label()));
        }
        match current.value_class() {
            preserves::ValueClass::Atomic(_) | preserves::ValueClass::Embedded => {}
            preserves::ValueClass::Compound(preserves::CompoundClass::Record)
            | preserves::ValueClass::Compound(preserves::CompoundClass::Sequence)
            | preserves::ValueClass::Compound(preserves::CompoundClass::Set) => {
                for child in current.iter() {
                    stack.push(crate::codec::value_to_iovalue(&child));
                }
            }
            preserves::ValueClass::Compound(preserves::CompoundClass::Dictionary) => {
                for (key, value) in current.entries() {
                    stack.push(crate::codec::value_to_iovalue(&key));
                    stack.push(crate::codec::value_to_iovalue(&value));
                }
            }
        }
    }
    debug_assert!(stack.is_empty());
    debug_assert!(!FORBIDDEN_REDACTION_MARKERS.is_empty());
    None
}
