//! Root integration tests for `crate::watchdog`: ledger, catalog, and MCP classification of
//! supervision artifacts, plus cross-module malformed link rejection. Pure facade tests live in
//! `molten-runtime-policy-shell`.

#![cfg(test)]

use crate::watchdog::*;

type IoValue = preserves::IOValue;
type PackedValue = molten_preserves_core::model::PackedValue;
type ListInput = crate::inventory::ListInput;
type VisibilityInput = crate::inventory::VisibilityInput;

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
    crate::codec::iovalue_from_packed(value).expect("shell value")
}

#[test]
fn ledger_catalog_and_mcp_classify_supervision_artifacts() {
    let suite_value = supervision_fixture_suite_value().expect("fixture suite");
    let run = run_service_supervision_suite_value(&suite_value).expect("run supervision");
    let report = shell(&run.value);
    let gate = gate_service_supervision_report(&report).expect("gate supervision report");
    assert_eq!(crate::journal::artifact_kind(&suite_value), "service-supervision-suite");
    assert_eq!(crate::journal::artifact_kind(&report), "service-supervision-report");
    assert_eq!(crate::journal::artifact_kind(&shell(&gate.value)), "service-supervision-gate-receipt");
    assert_eq!(crate::journal::artifact_kind(&shell(&run.failure_markers[0])), "service-failure");
    assert_eq!(crate::journal::artifact_kind(&shell(&run.monitor_notifications[0])), "service-monitor-notification");

    let denied = run_service_supervision_suite_value(&suite_with_attempt(2)).expect("denied supervision");
    assert_eq!(crate::journal::artifact_kind(&shell(&denied.cleanup_receipts[0])), "service-cleanup-receipt");
    assert_eq!(crate::journal::artifact_kind(&shell(&denied.retractions[0])), "service-retraction");
    assert_eq!(crate::journal::artifact_kind(&shell(&denied.retention_inputs[0])), "service-retention-input");

    let dir = temp_dir("service-supervision-catalog");
    let catalog_root = dir.join("registry");
    let ledger_root = dir.join("ledger");
    let imported = crate::journal::import_artifact(&ledger_root, &report).expect("ledger import supervision report");
    assert_eq!(imported.artifact_kind, "service-supervision-report");
    let listed = crate::inventory::list(&catalog_root, Some(&ledger_root), &ListInput {
        kind: Some("service-supervision-report".to_string()),
        visibility: VisibilityInput::default(),
    })
    .expect("catalog list supervision report");
    assert_eq!(listed.items.len(), 1);
    assert!(
        crate::codec::to_text(&listed.value)
            .expect("render catalog result")
            .contains("ledger-kind:service-supervision-report")
    );
    let request = crate::inventory_api::mcp_request_value("catalog.list", vec![crate::codec::record("kind", vec![
        crate::codec::string("service-supervision-report"),
    ])])
    .expect("MCP request");
    let mcp =
        crate::inventory_api::call(&catalog_root, Some(&ledger_root), &request).expect("MCP list supervision report");
    assert_eq!(mcp.decision, "pass");
    assert!(
        crate::codec::to_text(&mcp.response_value)
            .expect("render MCP response")
            .contains("service-supervision-report")
    );
}

#[test]
fn malformed_os_parentage_is_not_supervision_evidence() {
    let value = crate::codec::parse_text(
        "<service-link-v1 \"molten.service.link.v1\" <supervisor-id \"supervisor:web\"> <parent-service \"1234\"> \
         <child-service \"svc:web\"> <propagation \"restart\"> <policy []> <checks [<check \"logical-supervision\" \
         \"pass\">]>>",
    )
    .expect("parse malformed link");
    assert!(crate::registry::parse_service_link(&value).is_err());
}
