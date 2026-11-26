//! Facade tests that need the shell's Preserves text syntax.

use super::*;

fn parse_text(source: &str) -> IoValue {
    crate::preserves_rail::parse_text(source).expect("text parses")
}

fn evidence() -> EvidenceInput {
    let two_service = parse_suite(&two_service_suite_value().expect("suite")).expect("parse suite");
    two_service.evidence
}

#[test]
fn malformed_manifest_denies_before_execution() {
    let malformed = parse_text("<service-manifest-v1 \"molten.service.manifest.v1\" <service-id \"svc:x\">>");
    let suite = SuiteInput {
        manifests: vec![malformed],
        demands: Vec::new(),
        statuses: Vec::new(),
        evidence: evidence(),
    };
    let error = suite_value(&suite).expect_err("malformed manifest denied");
    assert!(matches!(error, crate::error::Failure::InvalidHarness(_)), "unexpected class: {error:?}");
}

#[test]
fn a_rendered_report_parses_back_to_the_same_run() {
    let run = run_suite_value(&two_service_suite_value().expect("suite")).expect("run");
    let rendered = crate::preserves_rail::to_text(&run.value).expect("render report");
    let reparsed = parse_text(&rendered);
    assert_eq!(parse_report(&reparsed).expect("parse rendered report"), run);
    assert_eq!(replay_report(&reparsed).expect("replay rendered report").decision, "pass");
}

#[test]
fn summary_falls_back_to_the_service_record_summary() {
    let suite = parse_suite(&two_service_suite_value().expect("suite")).expect("parse suite");
    let manifest = crate::preserves_rail::iovalue_from_packed(&suite.manifests[0].value).expect("manifest value");
    let rendered = summary(&manifest).expect("manifest summary");
    assert!(rendered.starts_with("service manifest id=svc:backend"), "unexpected summary: {rendered}");
    let unrelated = parse_text("<not-a-service-record>");
    assert!(summary(&unrelated).is_err());
}
