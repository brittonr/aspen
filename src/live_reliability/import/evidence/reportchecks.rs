//! Checker result binding and bounded report validation for external live reliability evidence.

pub(super) fn validate_checked(expected: &super::Expected, evidence: &super::Observed) -> Result<(), super::Issue> {
    let history_ref = super::document_ref(&evidence.history).map_err(|_| super::Issue::History)?;
    let report_ref = super::document_ref(&evidence.report).map_err(|_| super::Issue::Checker)?;
    let is_refs_mismatch = expected.checked.history_ref != history_ref || expected.checked.report_ref != report_ref;
    let is_report_mismatch = expected.identities.get("checker") != Some(&expected.checked.checker_ref)
        || expected.checked.report != evidence.report;
    if is_refs_mismatch || is_report_mismatch {
        return Err(super::Issue::Checker);
    }
    match (
        expected.identities.get("reference-checker"),
        &evidence.reference_report,
        &expected.reference_checked,
    ) {
        (None, None, None) => {}
        (Some(reference), Some(report), Some(checked)) => {
            let is_distinct_checker_bad = reference != &checked.checker_ref
                || checked.checker_ref == expected.checked.checker_ref
                || checked.executable_blake3 == expected.checked.executable_blake3;
            let is_report_binding_bad = checked.history_ref != history_ref
                || checked.report != *report
                || checked.report_ref != super::document_ref(report).map_err(|_| super::Issue::Checker)?;
            if is_distinct_checker_bad || is_report_binding_bad {
                return Err(super::Issue::Checker);
            }
        }
        _ => return Err(super::Issue::Checker),
    }
    debug_assert_eq!(expected.checked.history_ref, history_ref);
    debug_assert_eq!(expected.checked.report_ref, report_ref);
    Ok(())
}

pub(super) fn validate_report<'a>(
    expected: &super::Expected,
    evidence: &'a super::Observed,
) -> Result<&'a str, super::Issue> {
    let report = &evidence.report;
    let verdict = report["verdict"].as_str().ok_or(super::Issue::Checker)?;
    let is_header_bad = report["schema_version"] != 1
        || report["model"] != "register"
        || report["checker_id"] != "chaoscontrol-semantic-checker.v1";
    let is_history_binding_bad = report["profile_id"] != evidence.history["profile"]["profile_id"]
        || report["bounds"] != evidence.history["profile"]["bounds"]
        || report["completeness"] != evidence.history["completeness"];
    let is_id_or_verdict_bad = !report["history_id"].as_str().is_some_and(crate::live_reliability::checker::reference)
        || !matches!(verdict, "valid" | "invalid" | "unknown");
    if is_header_bad || is_history_binding_bad || is_id_or_verdict_bad {
        return Err(super::Issue::Checker);
    }
    let is_size_exceeded = witness_bytes(report)? > expected.max_witness_bytes
        || evidence.reference_report.as_ref().map_or(Ok(0), witness_bytes)? > expected.max_witness_bytes;
    let is_witness_shape_bad = !report["witness"].is_array()
        || (verdict == "invalid") != report["invalid"].is_object()
        || (verdict == "unknown") != report["unknown"].is_object();
    let is_unexpected_witness = verdict != "valid" && report["witness"].as_array().is_some_and(|w| !w.is_empty());
    if is_size_exceeded || is_witness_shape_bad || is_unexpected_witness {
        return Err(super::Issue::Witness);
    }
    if let Some(reference) = &evidence.reference_report
        && (reference["history_id"] != report["history_id"]
            || reference["model"] != report["model"]
            || reference["bounds"] != report["bounds"]
            || !matches!(reference["verdict"].as_str(), Some("valid" | "invalid" | "unknown"))
            || !expected
                .identities
                .get("reference-checker")
                .is_some_and(|r| crate::live_reliability::checker::reference(r)))
    {
        return Err(super::Issue::Checker);
    }
    debug_assert!(matches!(verdict, "valid" | "invalid" | "unknown"));
    debug_assert_eq!(report["model"], "register");
    Ok(verdict)
}

/// Compact size of one checker report; both reports stay within the witness bound, which keeps
/// `super::max_input_bytes` a bound on every importable `observed.json`.
// r[impl molten.testing.live_reliability_import_bounds]
fn witness_bytes(report: &serde_json::Value) -> Result<usize, super::Issue> {
    serde_json::to_vec(report).map(|bytes| bytes.len()).map_err(|_| super::Issue::Witness)
}
