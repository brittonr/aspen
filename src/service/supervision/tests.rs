//! Shell-side supervision tests: the `IOValue` facade keeps the pre-extraction refs and denials,
//! and supervision artifacts stay classified by the ledger, catalog and MCP surfaces.

use super::*;

type ListInput = crate::catalog::ListInput;
type VisibilityInput = crate::catalog::VisibilityInput;

fn temp_dir(label: &str) -> std::path::PathBuf {
    crate::test_support::cleanup_stale_molten_temp_dirs();
    static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let id = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let path = std::env::temp_dir().join(format!("molten-{label}-{}-{id}", std::process::id()));
    if path.exists() {
        std::fs::remove_dir_all(&path).expect("remove stale temp dir");
    }
    std::fs::create_dir_all(&path).expect("create temp dir");
    path
}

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
    crate::preserves_rail::iovalue_from_packed(value).expect("shell value")
}

fn hash(value: &IoValue) -> String {
    crate::preserves_rail::canonical_hash(value).expect("canonical hash")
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
    assert!(matches!(error, crate::error::Failure::InvalidHarness(_)));
    assert_eq!(
        error.to_string(),
        "invalid harness artifact: expected canonical content ref for service observer ref, got blake3:short: invalid \
         harness artifact: content ref must be blake3:<64 lowercase hex chars>, got blake3:short"
    );
    let negative = crate::preserves_rail::parse_text(&format!(
        "<service-supervision-report-v1 \"{}\">",
        crate::preserves_rail::SERVICE_SUPERVISION_REPORT_SCHEMA
    ))
    .expect("short report");
    let error = service_supervision_summary(&negative).expect_err("short report denied");
    assert_eq!(error.to_string(), "invalid harness artifact: expected <service-supervision-report-v1 ...>");
}

#[test]
fn ledger_catalog_and_mcp_classify_supervision_artifacts() {
    let suite_value = supervision_fixture_suite_value().expect("fixture suite");
    let run = run_service_supervision_suite_value(&suite_value).expect("run supervision");
    let report = shell(&run.value);
    let gate = gate_service_supervision_report(&report).expect("gate supervision report");
    assert_eq!(crate::ledger::artifact_kind(&suite_value), "service-supervision-suite");
    assert_eq!(crate::ledger::artifact_kind(&report), "service-supervision-report");
    assert_eq!(crate::ledger::artifact_kind(&shell(&gate.value)), "service-supervision-gate-receipt");
    assert_eq!(crate::ledger::artifact_kind(&shell(&run.failure_markers[0])), "service-failure");
    assert_eq!(crate::ledger::artifact_kind(&shell(&run.monitor_notifications[0])), "service-monitor-notification");

    let denied = run_service_supervision_suite_value(&suite_with_attempt(2)).expect("denied supervision");
    assert_eq!(crate::ledger::artifact_kind(&shell(&denied.cleanup_receipts[0])), "service-cleanup-receipt");
    assert_eq!(crate::ledger::artifact_kind(&shell(&denied.retractions[0])), "service-retraction");
    assert_eq!(crate::ledger::artifact_kind(&shell(&denied.retention_inputs[0])), "service-retention-input");

    let dir = temp_dir("service-supervision-catalog");
    let catalog_root = dir.join("registry");
    let ledger_root = dir.join("ledger");
    let imported = crate::ledger::import_artifact(&ledger_root, &report).expect("ledger import supervision report");
    assert_eq!(imported.artifact_kind, "service-supervision-report");
    let listed = crate::catalog::list(&catalog_root, Some(&ledger_root), &ListInput {
        kind: Some("service-supervision-report".to_string()),
        visibility: VisibilityInput::default(),
    })
    .expect("catalog list supervision report");
    assert_eq!(listed.items.len(), 1);
    assert!(
        crate::preserves_rail::to_text(&listed.value)
            .expect("render catalog result")
            .contains("ledger-kind:service-supervision-report")
    );
    let request =
        crate::catalog_mcp::mcp_request_value("catalog.list", vec![crate::preserves_rail::record("kind", vec![
            crate::preserves_rail::string("service-supervision-report"),
        ])])
        .expect("MCP request");
    let mcp =
        crate::catalog_mcp::call(&catalog_root, Some(&ledger_root), &request).expect("MCP list supervision report");
    assert_eq!(mcp.decision, "pass");
    assert!(
        crate::preserves_rail::to_text(&mcp.response_value)
            .expect("render MCP response")
            .contains("service-supervision-report")
    );
}

#[test]
fn malformed_os_parentage_is_not_supervision_evidence() {
    let value = crate::preserves_rail::parse_text(
        "<service-link-v1 \"molten.service.link.v1\" <supervisor-id \"supervisor:web\"> <parent-service \"1234\"> \
         <child-service \"svc:web\"> <propagation \"restart\"> <policy []> <checks [<check \"logical-supervision\" \
         \"pass\">]>>",
    )
    .expect("parse malformed link");
    assert!(crate::service_records::parse_service_link(&value).is_err());
}
