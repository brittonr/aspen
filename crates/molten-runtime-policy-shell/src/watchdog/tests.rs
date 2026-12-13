//! Shell-side supervision facade tests: the `IOValue` facade keeps the pre-extraction refs and
//! denials. Ledger, catalog, and MCP classification tests live in root `src/watchdog_tests.rs`.

use super::*;

fn suite_with_attempt(attempt: u64) -> IoValue {
    let suite = parse_service_supervision_suite(&supervision_fixture_suite_value().expect("fixture suite"))
        .expect("parse fixture suite");
    service_supervision_suite_value(&ServiceSupervisionSuiteInput {
        manifest: suite.manifest.value,
        links: suite.links.into_iter().map(|link| link.value).collect(),
        monitors: suite.monitors.into_iter().map(|monitor| monitor.value).collect(),
        restart_policy: suite.restart_policy.value,
        owned_state: suite.owned_state.value,
        restart_attempt: attempt,
        logical_step: 0,
        evidence: suite.evidence,
    })
    .expect("suite with attempt")
}

fn shell(value: &PackedValue) -> IoValue {
    molten_preserves_shell::iovalue_from_packed(value).expect("shell value")
}

fn hash(value: &IoValue) -> String {
    molten_preserves_shell::canonical_hash(value).expect("canonical hash")
}

// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
#[test]
fn facade_keeps_the_pre_extraction_refs() {
    let suite_value = supervision_fixture_suite_value().expect("fixture suite");
    assert_eq!(hash(&suite_value), "blake3:c66c676e31045e95fa76cc4cd303048e80adc4da09563db01627568892de46d2");
    let run = run_service_supervision_suite_value(&suite_value).expect("run supervision");
    let report = service_supervision_report_value(ReportValueInput {
        suite_value: &packed(&suite_value).expect("packed suite"),
        failure_markers: &run.failure_markers,
        statuses: &run.statuses,
        lifecycle_receipts: &run.lifecycle_receipts,
        monitor_notifications: &run.monitor_notifications,
        restart_decisions: &run.restart_decisions,
        scheduled_demands: &run.scheduled_demands,
        cleanup_receipts: &run.cleanup_receipts,
        retractions: &run.retractions,
        retention_inputs: &run.retention_inputs,
    })
    .expect("report value");
    assert_eq!(hash(&report), "blake3:8d24fdf32e1e28bbd6207dccb0472cc9afb3f2827efde7442b457f04a0c8bead");
    let gate = gate_service_supervision_report(&report).expect("gate");
    assert_eq!(gate.receipt_ref, "blake3:56df5c5308c14d30d0c1aaae2e9a6ef0cfe538f816edd260b0a163d5076349e2");
    let receipt = parse_service_supervision_gate_receipt(&shell(&gate.value)).expect("receipt");
    assert_eq!(receipt.receipt_ref, gate.receipt_ref);
    let denied = run_service_supervision_suite_value(&suite_with_attempt(2)).expect("denied supervision");
    assert_eq!(denied.report_ref, "blake3:03339ecf481e398082067e63a16cab772268662c07a8c51d33229880f3d2d8dc");
    let replay = replay_service_supervision_report(&shell(&denied.value)).expect("replay");
    assert_eq!(replay.actual_report_ref, denied.report_ref);
    let owned_state = parse_service_owned_state(&shell(&denied.suite_value)).expect_err("suite is not owned state");
    assert_eq!(owned_state.to_string(), "invalid harness artifact: expected <service-owned-state-v1 ...>");
}

// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
#[test]
fn facade_keeps_the_pre_extraction_denials() {
    let bad_ref = ServiceOwnedStateInput {
        service_id: "svc:web".to_string(),
        manifest_ref: None,
        owned_assertion_refs: Vec::new(),
        observer_refs: vec!["blake3:short".to_string()],
        live_ref_refs: Vec::new(),
        exposed_ref_refs: Vec::new(),
        pending_effect_refs: Vec::new(),
        foreign_ref_claims: Vec::new(),
    };
    let error = service_owned_state_value(&bad_ref).expect_err("short ref denied");
    assert!(matches!(error, molten_node_host::error::Failure::InvalidHarness(_)));
    assert_eq!(
        error.to_string(),
        "invalid harness artifact: expected canonical content ref for service observer ref, got blake3:short: invalid \
         harness artifact: content ref must be blake3:<64 lowercase hex chars>, got blake3:short"
    );
    let negative = molten_preserves_shell::parse_text(&format!(
        "<service-supervision-report-v1 \"{}\">",
        molten_preserves_shell::SERVICE_SUPERVISION_REPORT_SCHEMA
    ))
    .expect("short report");
    let error = service_supervision_summary(&negative).expect_err("short report denied");
    assert_eq!(error.to_string(), "invalid harness artifact: expected <service-supervision-report-v1 ...>");
}
