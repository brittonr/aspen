//! The records the shell's parity capture built beyond the shared fixtures: a status in every
//! state, deny forms of the decision and receipts, a manifest without dependencies and a lifecycle
//! receipt carrying a sensitive marker.

use molten_preserves_core::model::*;

use super::super::*;
use super::fixtures::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

pub(super) const STATES: [&str; 7] = [
    "demanded", "waiting", "starting", "ready", "degraded", "failed", "stopped",
];

pub(super) fn capture_status(manifest_ref: &str, state: &str) -> PackedValue {
    service_status_value(&ServiceStatusInput {
        service_id: "svc:web".to_string(),
        state: state.to_string(),
        manifest_ref: Some(manifest_ref.to_string()),
        demand_refs: vec![test_ref("demand")],
        dependency_status_refs: vec![test_ref("dep-status")],
        readiness_assertion_refs: vec![test_ref("ready")],
        failure_refs: vec![test_ref("failure")],
        restart_count: 3,
        monitor_refs: vec![test_ref("monitor")],
        replay_refs: vec![test_ref("replay")],
    })
    .expect("capture status")
}

pub(super) fn deny_decision(policy_ref: &str) -> PackedValue {
    service_restart_decision_value(&ServiceRestartDecisionInput {
        decision: "deny".to_string(),
        service_id: "svc:web".to_string(),
        manifest_ref: None,
        policy_ref: policy_ref.to_string(),
        attempt: 3,
        max_attempts: 2,
        window_step: 7,
        backoff_slot: 2,
        prior_lifecycle_refs: Vec::new(),
        authority_refs: Vec::new(),
        resource_refs: Vec::new(),
        diagnostics: vec!["restart budget exhausted".to_string()],
    })
    .expect("deny decision")
}

pub(super) fn bare_lifecycle(operation: &str, decision: &str, diagnostic: &str) -> PackedValue {
    service_lifecycle_receipt_value(&ServiceLifecycleReceiptInput {
        operation: operation.to_string(),
        decision: decision.to_string(),
        service_id: "svc:web".to_string(),
        manifest_ref: None,
        status_ref: None,
        authority_refs: Vec::new(),
        resource_refs: Vec::new(),
        effect_profile_refs: Vec::new(),
        supervision_refs: Vec::new(),
        diagnostics: vec![diagnostic.to_string()],
    })
    .expect("bare lifecycle")
}

pub(super) fn deny_cleanup() -> PackedValue {
    service_cleanup_receipt_value(&ServiceCleanupReceiptInput {
        decision: "deny".to_string(),
        service_id: "svc:web".to_string(),
        manifest_ref: None,
        authority_refs: Vec::new(),
        owned_assertion_refs: Vec::new(),
        observer_refs: Vec::new(),
        live_ref_refs: Vec::new(),
        exposed_ref_refs: Vec::new(),
        pending_effect_refs: Vec::new(),
        retraction_refs: Vec::new(),
        revocation_refs: Vec::new(),
        retention_refs: vec![test_ref("retention")],
        diagnostics: vec!["retention still gates".to_string()],
    })
    .expect("deny cleanup")
}

/// Every captured record, under its parity name.
pub(super) fn parity_values() -> Vec<(String, PackedValue)> {
    let core = base();
    let aux = aux();
    let receipts = receipts(&core, &aux);
    let mut no_deps = manifest_input();
    no_deps.dependencies.clear();
    let mut values = vec![
        ("manifest".to_string(), core.manifest.clone()),
        ("demand".to_string(), core.demand),
        ("status".to_string(), core.status),
        ("supervisor".to_string(), aux.supervisor),
        ("link".to_string(), aux.link),
        ("monitor".to_string(), aux.monitor),
        ("restart-policy".to_string(), aux.restart),
        ("restart-decision-pass".to_string(), receipts.decision),
        ("lifecycle-pass".to_string(), receipts.lifecycle),
        ("cleanup-pass".to_string(), receipts.cleanup),
        ("restart-decision-deny".to_string(), deny_decision(&aux.restart_ref)),
        ("lifecycle-deny".to_string(), bare_lifecycle("start", "deny", "missing manifest")),
        ("cleanup-deny".to_string(), deny_cleanup()),
        ("manifest-no-deps".to_string(), service_manifest_value(&no_deps).expect("no-deps manifest")),
        ("lifecycle-secret".to_string(), bare_lifecycle("fail", "diagnostic", "<secret do-not-render>")),
    ];
    let statuses = STATES.iter().map(|state| (format!("status-{state}"), capture_status(&core.manifest_ref, state)));
    values.extend(statuses);
    values
}

/// The identity the record's reader reports.
pub(super) fn parsed_ref(value: &PackedValue) -> String {
    match parse_service_record(value).expect("service record") {
        ServiceRecord::Manifest(record) => record.manifest_ref,
        ServiceRecord::Demand(record) => record.demand_ref,
        ServiceRecord::Status(record) => record.status_ref,
        ServiceRecord::Supervisor(record) => record.supervisor_ref,
        ServiceRecord::Link(record) => record.link_ref,
        ServiceRecord::Monitor(record) => record.monitor_ref,
        ServiceRecord::RestartPolicy(record) => record.policy_ref,
        ServiceRecord::RestartDecision(record) => record.decision_ref,
        ServiceRecord::LifecycleReceipt(record) => record.receipt_ref,
        ServiceRecord::CleanupReceipt(record) => record.receipt_ref,
    }
}

/// The identity the specific reader of the record's kind reports.
pub(super) fn typed_ref(value: &PackedValue) -> String {
    let label = match value {
        PackedValue::Record(record) => record.label.as_symbol().unwrap_or_default().to_string(),
        _ => String::new(),
    };
    match label.as_str() {
        "service-manifest-v1" => parse_service_manifest(value).map(|record| record.manifest_ref),
        "service-demand-v1" => parse_service_demand(value).map(|record| record.demand_ref),
        "service-status-v1" => parse_service_status(value).map(|record| record.status_ref),
        "service-supervisor-v1" => parse_service_supervisor(value).map(|record| record.supervisor_ref),
        "service-link-v1" => parse_service_link(value).map(|record| record.link_ref),
        "service-monitor-v1" => parse_service_monitor(value).map(|record| record.monitor_ref),
        "service-restart-policy-v1" => parse_service_restart_policy(value).map(|record| record.policy_ref),
        "service-restart-decision-v1" => parse_service_restart_decision(value).map(|record| record.decision_ref),
        "service-lifecycle-receipt-v1" => parse_service_lifecycle_receipt(value).map(|record| record.receipt_ref),
        _ => parse_service_cleanup_receipt(value).map(|record| record.receipt_ref),
    }
    .expect("typed reader")
}
