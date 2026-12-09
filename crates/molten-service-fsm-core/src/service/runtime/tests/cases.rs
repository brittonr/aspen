//! Suite scenarios: starts, admission denials, dependency waits and cycles, and replay.

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
#[test]
fn rejects_malformed_content_refs() {
    for invalid in [
        "blake3:fixture",
        "blake3:0123456789ABCDEF0123456789abcdef0123456789abcdef0123456789abcdef",
        "blake3:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdeg",
    ] {
        let mut evidence = evidence();
        evidence.authority_refs = vec![invalid.to_string()];
        let error = suite_value(&SuiteInput {
            manifests: vec![manifest("svc:bad-ref", Vec::new())],
            demands: Vec::new(),
            statuses: Vec::new(),
            evidence,
        })
        .expect_err("malformed service runtime ref denied");
        assert!(error.to_string().contains("canonical blake3 content ref"), "unexpected error: {error}");
    }
}

// r[verify molten.sam_service_supervision.spec.demand_start]
// r[verify molten.sam_service_demand_runtime.spec.admitted_demand_start]
// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
#[test]
fn two_service_demand_starts_dependency_then_frontend() {
    let suite_value = two_service_suite_value().expect("two service suite");
    let run = run_suite_value(&suite_value).expect("run services");
    assert_eq!(run.readiness_assertions.len(), 2);
    let receipts = run.lifecycle_receipts.iter().map(receipt).collect::<Vec<_>>();
    assert_eq!(receipts.iter().filter(|receipt| receipt.decision == "pass").count(), 2);
    let services = receipts.iter().map(|receipt| receipt.service_id.as_str()).collect::<Vec<_>>();
    assert_eq!(services, ["svc:backend", "svc:frontend"]);
    replay_report(&run.value).expect("replay service runtime report");
}

// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
#[test]
fn missing_authority_denies_before_side_effects() {
    let run = run_with_missing_evidence(|evidence| evidence.authority_refs.clear());
    assert!(run.readiness_assertions.is_empty());
    let receipt = receipt(&run.lifecycle_receipts[0]);
    assert_eq!(receipt.decision, "deny");
    assert!(receipt.diagnostics.iter().any(|diagnostic| diagnostic.contains("authority")));
}

// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
#[test]
fn missing_source_gate_denies_before_side_effects() {
    let run = run_with_missing_evidence(|evidence| evidence.source_gate_refs.clear());
    assert!(run.readiness_assertions.is_empty());
    let receipt = receipt(&run.lifecycle_receipts[0]);
    assert_eq!(receipt.decision, "deny");
    assert!(receipt.diagnostics.iter().any(|diagnostic| diagnostic.contains("source-gate")));
}

// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
#[test]
fn unmet_dependency_waits_without_readiness() {
    let run =
        run_suite_value(&single_service_suite("svc:frontend", vec!["svc:backend".to_string()])).expect("run services");
    assert!(run.readiness_assertions.is_empty());
    let receipt = receipt(&run.lifecycle_receipts[0]);
    assert_eq!(receipt.operation, "dependency-wait");
    assert_eq!(receipt.decision, "diagnostic");
}

// r[verify molten.sam_service_demand_runtime.spec.dependency_resolution]
// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
#[test]
fn dependency_cycle_denies_without_readiness() {
    let run = run_suite_value(&cycle_suite()).expect("run services");
    assert!(run.readiness_assertions.is_empty());
    let receipts = run.lifecycle_receipts.iter().map(receipt).collect::<Vec<_>>();
    assert_eq!(receipts.len(), 2);
    assert!(receipts.iter().all(|receipt| receipt.decision == "deny"));
    let is_cycle_reported =
        |receipt: &ServiceLifecycleReceipt| receipt.diagnostics.iter().any(|diagnostic| diagnostic.contains("cycle"));
    assert!(receipts.iter().all(is_cycle_reported));
}

// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
#[test]
fn a_ready_status_in_the_suite_satisfies_the_dependency() {
    let two_service = run_suite_value(&two_service_suite_value().expect("suite")).expect("run");
    let frontend = manifest("svc:frontend", vec!["svc:backend".to_string()]);
    let frontend_demand = demand("svc:frontend", &frontend);
    let suite = suite_of(vec![frontend], vec![frontend_demand], vec![two_service.statuses[0].clone()]);
    let run = run_suite_value(&suite).expect("run");
    assert_eq!(run.readiness_assertions.len(), 1);
    assert_eq!(run.statuses.len(), 2);
    assert_eq!(receipt(&run.lifecycle_receipts[0]).decision, "pass");
}

// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
#[test]
fn malformed_manifest_denies_before_execution() {
    let suite = SuiteInput {
        manifests: vec![truncated_manifest()],
        demands: Vec::new(),
        statuses: Vec::new(),
        evidence: evidence(),
    };
    assert!(suite_value(&suite).is_err());
}

// r[verify molten.sam_service_demand_runtime.spec.owned_assertion_replay]
// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
#[test]
fn replay_detects_changed_dependency_identity() {
    let run = run_suite_value(&two_service_suite_value().expect("two service suite")).expect("run services");
    assert!(replay_report(&tampered_two_service_report(&run)).is_err());
    assert_eq!(replay_report(&run.value).expect("replay").decision, "pass");
}

// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
#[test]
fn parsed_reports_round_trip_their_run() {
    let run = run_suite_value(&two_service_suite_value().expect("suite")).expect("run");
    assert_eq!(parse_report(&run.value).expect("parse report"), run);
    let suite = parse_suite(&run.suite_value).expect("parse suite");
    assert_eq!(suite.suite_ref, run.suite_ref);
    assert_eq!(run_suite(&suite).expect("rerun"), run);
}

// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
#[test]
fn suite_and_report_readers_deny_with_the_shell_messages() {
    let run = run_suite_value(&two_service_suite_value().expect("suite")).expect("run");
    let suite_as_report = parse_report(&run.suite_value).expect_err("suite is not a report");
    assert_eq!(suite_as_report.to_string(), "expected <service-runtime-report-v1 ...>");
    let report_as_suite = parse_suite(&run.value).expect_err("report is not a suite");
    assert_eq!(report_as_suite.to_string(), "expected <service-runtime-suite-v1 ...>");
    let unchecked = record("service-runtime-suite-v1", vec![
        string(SERVICE_RUNTIME_SUITE_SCHEMA),
        record("manifests", vec![sequence(Vec::new())]),
        record("demands", vec![sequence(Vec::new())]),
        record("statuses", vec![sequence(Vec::new())]),
        evidence_value(&evidence()),
        passing_checks(&["explicit-startup-evidence"]),
    ]);
    let error = parse_suite(&unchecked).expect_err("unchecked suite denied");
    assert_eq!(error.to_string(), "service runtime suite missing passing canonical-service-runtime-suite check");
}
