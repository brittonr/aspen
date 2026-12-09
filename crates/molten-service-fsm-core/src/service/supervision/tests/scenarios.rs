//! The shell's supervision scenarios, run on `PackedValue`.

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
use crate::service_records::*;

#[test]
// r[verify molten.sam_service_supervision.spec.supervision]
// r[verify molten.sam_service_supervision_cleanup.spec.logical_supervision]
// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
fn failure_notifies_monitors_and_restart_passes() {
    let suite_value = supervision_fixture_suite_value().expect("fixture suite");
    let run = run_service_supervision_suite_value(&suite_value).expect("run supervision");
    assert_eq!(run.monitor_notifications.len(), 2);
    assert_eq!(run.scheduled_demands.len(), 1);
    let decision = parse_service_restart_decision(&run.restart_decisions[0]).expect("decision");
    assert_eq!(decision.decision, "pass");
    let lifecycle = parse_service_lifecycle_receipt(&run.lifecycle_receipts[0]).expect("lifecycle");
    assert_eq!(lifecycle.operation, "fail");
    assert_eq!(lifecycle.supervision_refs.len(), 5);
    replay_service_supervision_report(&run.value).expect("replay supervision report");
    let gate = gate_service_supervision_report(&run.value).expect("gate supervision report");
    assert_eq!(gate.decision, "pass");
    assert_eq!(gate.monitor_count, 2);
    assert_eq!(gate.restart_decision.as_deref(), Some("pass"));
    let receipt = parse_service_supervision_gate_receipt(&gate.value).expect("parse gate receipt");
    assert_eq!(receipt.decision, "pass");
    assert_eq!(receipt.report_ref, run.report_ref);
}

#[test]
// r[verify molten.sam_service_supervision_cleanup.spec.bounded_restart]
// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
fn restart_budget_exhausted_cleans_and_publishes_final_status() {
    let run = run_service_supervision_suite_value(&suite_with_attempt(2)).expect("run supervision");
    assert!(run.scheduled_demands.is_empty());
    assert_eq!(run.cleanup_receipts.len(), 1);
    assert_eq!(run.retractions.len(), 5);
    assert_eq!(run.statuses.len(), 2);
    let decision = parse_service_restart_decision(&run.restart_decisions[0]).expect("decision");
    assert_eq!(decision.decision, "deny");
    assert!(decision.diagnostics.iter().any(|diagnostic| diagnostic.contains("budget")));
}

#[test]
// r[verify molten.sam_service_supervision.spec.cleanup]
// r[verify molten.sam_service_supervision_cleanup.spec.owned_cleanup]
// r[verify molten.sam_service_supervision_cleanup.spec.cleanup_replay_retention]
// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
fn revocation_retracts_owned_state_and_binds_retention() {
    let mut suite = fixture_suite();
    suite.evidence.revocation_refs = vec![test_ref("revocation")];
    let owned_state = suite.owned_state.value.clone();
    let run = run_service_supervision_suite_value(&rebuild(suite, owned_state, 0, 0)).expect("run revoked supervision");
    assert_eq!(run.cleanup_receipts.len(), 1);
    assert_eq!(run.retention_inputs.len(), 1);
    let cleanup = parse_service_cleanup_receipt(&run.cleanup_receipts[0]).expect("cleanup");
    assert_eq!(cleanup.decision, "pass");
    assert_eq!(cleanup.revocation_refs.len(), 1);
    assert_eq!(cleanup.retraction_refs.len(), 5);
}

#[test]
// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
fn foreign_state_is_not_deleted() {
    let suite_value = rebuild(fixture_suite(), foreign_owned_state(), 2, 0);
    let run = run_service_supervision_suite_value(&suite_value).expect("run foreign cleanup");
    assert!(run.retractions.is_empty());
    let cleanup = parse_service_cleanup_receipt(&run.cleanup_receipts[0]).expect("cleanup");
    assert_eq!(cleanup.decision, "deny");
    assert!(cleanup.diagnostics.iter().any(|diagnostic| diagnostic.contains("foreign")));
}

#[test]
// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
fn resource_denial_prevents_restart_and_cleans_owned_state() {
    let mut suite = fixture_suite();
    suite.evidence.resource_refs.clear();
    let owned_state = suite.owned_state.value.clone();
    let run = run_service_supervision_suite_value(&rebuild(suite, owned_state, 0, 0))
        .expect("run resource denied supervision");
    assert!(run.scheduled_demands.is_empty());
    assert_eq!(run.cleanup_receipts.len(), 1);
    let decision = parse_service_restart_decision(&run.restart_decisions[0]).expect("decision");
    assert_eq!(decision.decision, "deny");
    assert!(decision.diagnostics.iter().any(|diagnostic| diagnostic.contains("resource")));
}

#[test]
// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
fn replay_detects_monitor_restart_and_cleanup_divergence() {
    let suite_value = suite_with_attempt(2);
    let run = run_service_supervision_suite_value(&suite_value).expect("run supervision");
    let mut monitor_report = parse_service_supervision_report(&run.value).expect("parse report");
    monitor_report.monitor_notifications.reverse();
    assert!(replay_service_supervision_report(&report_from_parts(&suite_value, &monitor_report)).is_err());

    let mut restart_report = parse_service_supervision_report(&run.value).expect("parse report");
    restart_report.restart_decisions[0] = tampered_restart_decision(&restart_report.restart_decisions[0]);
    assert!(replay_service_supervision_report(&report_from_parts(&suite_value, &restart_report)).is_err());

    let mut cleanup_report = parse_service_supervision_report(&run.value).expect("parse report");
    cleanup_report.retractions.pop();
    let tampered = report_from_parts(&suite_value, &cleanup_report);
    assert!(replay_service_supervision_report(&tampered).is_err());
    let gate = gate_service_supervision_report(&tampered).expect("gate tampered report");
    assert_eq!(gate.decision, "deny");
    assert!(gate.diagnostics.iter().any(|diagnostic| diagnostic.contains("replay failed")));
}

fn tampered_restart_decision(value: &PackedValue) -> PackedValue {
    let decision = parse_service_restart_decision(value).expect("decision");
    service_restart_decision_value(&ServiceRestartDecisionInput {
        decision: decision.decision,
        service_id: decision.service_id,
        manifest_ref: decision.manifest_ref,
        policy_ref: decision.policy_ref,
        attempt: decision.attempt,
        max_attempts: decision.max_attempts,
        window_step: decision.window_step,
        backoff_slot: decision.backoff_slot,
        prior_lifecycle_refs: decision.prior_lifecycle_refs,
        authority_refs: decision.authority_refs,
        resource_refs: decision.resource_refs,
        diagnostics: vec!["tampered restart diagnostic".to_string()],
    })
    .expect("tampered restart decision")
}

#[test]
// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
fn malformed_evidence_records_deny_the_gate_and_missing_evidence_denies_its_decision() {
    let run = run_service_supervision_suite_value(&suite_with_attempt(2)).expect("run supervision");
    let mut report = parse_service_supervision_report(&run.value).expect("parse report");
    report.retractions[0] = report.failure_markers[0].clone();
    let malformed = report_from_parts(&run.suite_value, &report);
    let error = gate_service_supervision_report(&malformed).expect_err("malformed retraction denies the gate");
    assert_eq!(error.to_string(), "expected <service-retraction-v1 ...>");

    let mut empty = parse_service_supervision_report(&run.value).expect("parse report");
    empty.failure_markers.clear();
    let gate = gate_service_supervision_report(&report_from_parts(&run.suite_value, &empty)).expect("gate");
    assert_eq!(gate.decision, "deny");
    assert!(gate.diagnostics.iter().any(|diagnostic| diagnostic.contains("requires a failure marker")));
}
