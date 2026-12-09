//! Tampered reports and malformed inputs keep the shell's refs, gate decisions and denial texts.

use super::goldens::*;
use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
#[test]
fn tampered_reports_keep_the_shell_replay_errors_and_gate_receipts() {
    let suite_value = suite_with_attempt(2);
    let run = run_service_supervision_suite_value(&suite_value).expect("run");
    let mut monitor_report = parse_service_supervision_report(&run.value).expect("parse");
    monitor_report.monitor_notifications.reverse();
    let monitor = report_from_parts(&suite_value, &monitor_report);
    check("tampered.monitor.report", &canonical_hash(&monitor));
    check_error("tampered.monitor.replay", replay_service_supervision_report(&monitor));
    check_gate("tampered.monitor", &monitor);
    let mut cleanup_report = parse_service_supervision_report(&run.value).expect("parse");
    cleanup_report.retractions.pop();
    let cleanup = report_from_parts(&suite_value, &cleanup_report);
    check("tampered.cleanup.report", &canonical_hash(&cleanup));
    check_error("tampered.cleanup.replay", replay_service_supervision_report(&cleanup));
    check_gate("tampered.cleanup", &cleanup);
    let mut empty_report = parse_service_supervision_report(&run.value).expect("parse");
    empty_report.failure_markers.clear();
    empty_report.statuses.clear();
    empty_report.lifecycle_receipts.clear();
    empty_report.restart_decisions.clear();
    let empty = report_from_parts(&suite_value, &empty_report);
    check("tampered.empty.report", &canonical_hash(&empty));
    check_gate("tampered.empty", &empty);
    check("tampered.empty.summary", &service_supervision_summary(&empty).expect("summary"));
}

// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
#[test]
fn readers_deny_other_records_with_the_shell_texts() {
    let fixture = supervision_fixture_suite_value().expect("fixture");
    let owned_state = fixture_suite().owned_state.value;
    check_error("err.owned_state.label", parse_service_owned_state(&fixture));
    check_error("err.report.label", parse_service_supervision_report(&fixture));
    check_error("err.gate_receipt.label", parse_service_supervision_gate_receipt(&fixture));
    check_error("err.suite.label", parse_service_supervision_suite(&owned_state));
    check_error("err.gate.label", gate_service_supervision_report(&fixture));
    check_error("err.replay.label", replay_service_supervision_report(&fixture));
    check_error("err.summary.label", service_supervision_summary(&fixture));
}

fn owned_state_input(service_id: &str) -> ServiceOwnedStateInput {
    ServiceOwnedStateInput {
        service_id: service_id.to_string(),
        manifest_ref: None,
        owned_assertion_refs: Vec::new(),
        observer_refs: Vec::new(),
        live_ref_refs: Vec::new(),
        exposed_ref_refs: Vec::new(),
        pending_effect_refs: Vec::new(),
        foreign_ref_claims: Vec::new(),
    }
}

// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
#[test]
fn owned_state_and_suite_mismatches_deny_with_the_shell_texts() {
    check_error("err.owned_state.service_id", service_owned_state_value(&owned_state_input("web")));
    let bad_ref = ServiceOwnedStateInput {
        observer_refs: vec!["blake3:short".to_string()],
        ..owned_state_input("svc:web")
    };
    check_error("err.owned_state.ref", service_owned_state_value(&bad_ref));
    let other_manifest = ServiceOwnedStateInput {
        manifest_ref: Some(test_ref("other-manifest")),
        ..owned_state_input("svc:web")
    };
    let other_owned = service_owned_state_value(&other_manifest).expect("other owned");
    check("err.owned_state.other_manifest", &canonical_hash(&other_owned));
    let mismatched = rebuild(fixture_suite(), other_owned, 0, 0);
    check("err.suite.mismatched", &canonical_hash(&mismatched));
    check_error("err.suite.manifest_mismatch", run_service_supervision_suite_value(&mismatched));
    let other_service = service_owned_state_value(&owned_state_input("svc:other")).expect("other service");
    let other_service_suite = rebuild(fixture_suite(), other_service, 0, 0);
    check_error("err.suite.service_mismatch", run_service_supervision_suite_value(&other_service_suite));
}

// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
#[test]
fn malformed_suite_fields_deny_with_the_shell_texts() {
    let fixture = supervision_fixture_suite_value().expect("fixture");
    let suite_field = |index, field| with_field(&fixture, "service-supervision-suite-v1", 10, index, field);
    let negative = suite_field(7, record("logical-step", vec![PackedValue::from(-1_i64)]));
    check_error("err.suite.negative_step", parse_service_supervision_suite(&negative));
    let schema = suite_field(0, string("molten.wrong.v1"));
    check_error("err.suite.schema", parse_service_supervision_suite(&schema));
    let checks = suite_field(9, checks_value(&[("canonical-service-supervision-suite", "pass")]));
    check_error("err.suite.checks", parse_service_supervision_suite(&checks));
    let string_attempt = suite_field(6, record("restart-attempt", vec![string("0")]));
    check_error("err.suite.string_attempt", parse_service_supervision_suite(&string_attempt));
}

// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
#[test]
fn suite_inputs_over_the_bound_or_with_bad_evidence_deny_with_the_shell_texts() {
    let suite = fixture_suite();
    let input = ServiceSupervisionSuiteInput {
        manifest: suite.manifest.value.clone(),
        links: Vec::new(),
        monitors: vec![suite.monitors[0].value.clone(); codec::MAX_SUPERVISION_ITEMS + 1],
        restart_policy: suite.restart_policy.value.clone(),
        owned_state: suite.owned_state.value.clone(),
        restart_attempt: 0,
        logical_step: 0,
        evidence: suite.evidence,
    };
    check_error("err.suite.monitor_bound", service_supervision_suite_value(&input));
    let bad_evidence = ServiceSupervisionSuiteInput {
        monitors: Vec::new(),
        evidence: ServiceSupervisionEvidenceInput {
            authority_refs: vec!["nope".to_string()],
            ..input.evidence.clone()
        },
        ..input
    };
    check_error("err.suite.evidence_ref", service_supervision_suite_value(&bad_evidence));
}
