//! The service record fixtures, built through the `IOValue` facade.

use super::super::*;

pub(super) fn canonical_hash(value: &IoValue) -> String {
    molten_preserves_shell::canonical_hash(value).expect("canonical hash")
}

pub(super) fn test_ref(label: &str) -> String {
    molten_preserves_shell::content_ref_from_bytes(label.as_bytes())
}

pub(super) fn manifest_input() -> ServiceManifestInput {
    ServiceManifestInput {
        service_id: "svc:web".to_string(),
        owner_authority_ref: test_ref("authority"),
        target_ref: test_ref("target"),
        dependencies: vec!["svc:db".to_string()],
        provided_assertion_refs: vec![test_ref("provided")],
        restart_policy_ref: test_ref("restart"),
        policy_refs: vec![test_ref("policy")],
        resource_refs: vec![test_ref("resource")],
        effect_profile_refs: vec![test_ref("effect")],
    }
}

fn demand(manifest_ref: &str) -> IoValue {
    service_demand_value(&ServiceDemandInput {
        demand_id: "demand:web".to_string(),
        service_id: "svc:web".to_string(),
        requester_ref: test_ref("requester"),
        manifest_ref: Some(manifest_ref.to_string()),
        policy_refs: vec![test_ref("policy")],
    })
    .expect("demand")
}

/// The shared fixture status (`ready`) when `state` is `None`, else the capture status in `state`.
fn status_record(manifest_ref: &str, demand_ref: &str, state: Option<&str>) -> IoValue {
    let is_captured = state.is_some();
    let refs = |label: &str| if is_captured { vec![test_ref(label)] } else { Vec::new() };
    service_status_value(&ServiceStatusInput {
        service_id: "svc:web".to_string(),
        state: state.unwrap_or("ready").to_string(),
        manifest_ref: Some(manifest_ref.to_string()),
        demand_refs: vec![if is_captured {
            test_ref("demand")
        } else {
            demand_ref.to_string()
        }],
        dependency_status_refs: vec![test_ref("dep-status")],
        readiness_assertion_refs: vec![test_ref("ready")],
        failure_refs: refs("failure"),
        restart_count: if is_captured { 3 } else { 0 },
        monitor_refs: refs("monitor"),
        replay_refs: vec![test_ref("replay")],
    })
    .expect("status")
}

fn supervision() -> [IoValue; 3] {
    let supervisor = service_supervisor_value(&ServiceSupervisorInput {
        supervisor_id: "supervisor:web".to_string(),
        service_ids: vec!["svc:web".to_string()],
        link_refs: vec![test_ref("link")],
        monitor_refs: vec![test_ref("monitor")],
        policy_refs: vec![test_ref("policy")],
    });
    let link = service_link_value(&ServiceLinkInput {
        supervisor_id: "supervisor:web".to_string(),
        parent_service_id: "svc:web".to_string(),
        child_service_id: "svc:web".to_string(),
        propagation: "restart".to_string(),
        policy_refs: vec![test_ref("policy")],
    });
    let monitor = service_monitor_value(&ServiceMonitorInput {
        monitor_id: "monitor:web".to_string(),
        service_id: "svc:web".to_string(),
        observer_ref: test_ref("observer"),
        notification_policy: "failure".to_string(),
        policy_refs: vec![test_ref("policy")],
    });
    [
        supervisor.expect("supervisor"),
        link.expect("link"),
        monitor.expect("monitor"),
    ]
}

fn restart_policy() -> IoValue {
    service_restart_policy_value(&ServiceRestartPolicyInput {
        policy_id: "restart:web".to_string(),
        max_attempts: 2,
        window_steps: 10,
        backoff_steps: 1,
        resource_refs: vec![test_ref("resource")],
    })
    .expect("restart policy")
}

fn decision(manifest_ref: Option<&str>, policy_ref: &str) -> IoValue {
    let is_pass = manifest_ref.is_some();
    let refs = |label: &str| if is_pass { vec![test_ref(label)] } else { Vec::new() };
    service_restart_decision_value(&ServiceRestartDecisionInput {
        decision: if is_pass { "pass" } else { "deny" }.to_string(),
        service_id: "svc:web".to_string(),
        manifest_ref: manifest_ref.map(ToString::to_string),
        policy_ref: policy_ref.to_string(),
        attempt: if is_pass { 1 } else { 3 },
        max_attempts: 2,
        window_step: if is_pass { 0 } else { 7 },
        backoff_slot: if is_pass { 0 } else { 2 },
        prior_lifecycle_refs: refs("prior"),
        authority_refs: refs("authority"),
        resource_refs: refs("resource"),
        diagnostics: if is_pass {
            Vec::new()
        } else {
            vec!["restart budget exhausted".to_string()]
        },
    })
    .expect("restart decision")
}

fn lifecycle(manifest_ref: &str, status_ref: &str, monitor_ref: &str) -> IoValue {
    service_lifecycle_receipt_value(&ServiceLifecycleReceiptInput {
        operation: "ready".to_string(),
        decision: "pass".to_string(),
        service_id: "svc:web".to_string(),
        manifest_ref: Some(manifest_ref.to_string()),
        status_ref: Some(status_ref.to_string()),
        authority_refs: vec![test_ref("authority-receipt")],
        resource_refs: vec![test_ref("resource-receipt")],
        effect_profile_refs: vec![test_ref("effect")],
        supervision_refs: vec![monitor_ref.to_string()],
        diagnostics: Vec::new(),
    })
    .expect("lifecycle")
}

pub(super) fn bare_lifecycle(operation: &str, decision: &str, diagnostic: &str) -> IoValue {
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

fn cleanup(manifest_ref: Option<&str>) -> IoValue {
    let is_pass = manifest_ref.is_some();
    let refs = |label: &str| if is_pass { vec![test_ref(label)] } else { Vec::new() };
    service_cleanup_receipt_value(&ServiceCleanupReceiptInput {
        decision: if is_pass { "pass" } else { "deny" }.to_string(),
        service_id: "svc:web".to_string(),
        manifest_ref: manifest_ref.map(ToString::to_string),
        authority_refs: refs("authority"),
        owned_assertion_refs: refs("owned"),
        observer_refs: refs("observer"),
        live_ref_refs: refs("live"),
        exposed_ref_refs: refs("exposed"),
        pending_effect_refs: refs("effect"),
        retraction_refs: refs("retraction"),
        revocation_refs: refs("revocation"),
        retention_refs: vec![test_ref("retention")],
        diagnostics: if is_pass {
            Vec::new()
        } else {
            vec!["retention still gates".to_string()]
        },
    })
    .expect("cleanup")
}

/// Every captured record, under its parity name.
pub(super) fn parity_values() -> Vec<(String, IoValue)> {
    let manifest = service_manifest_value(&manifest_input()).expect("manifest");
    let manifest_ref = canonical_hash(&manifest);
    let demand = demand(&manifest_ref);
    let status = status_record(&manifest_ref, &canonical_hash(&demand), None);
    let [supervisor, link, monitor] = supervision();
    let restart = restart_policy();
    let restart_ref = canonical_hash(&restart);
    let mut no_deps = manifest_input();
    no_deps.dependencies.clear();
    let mut values = vec![
        (
            "lifecycle-pass".to_string(),
            lifecycle(&manifest_ref, &canonical_hash(&status), &canonical_hash(&monitor)),
        ),
        ("manifest".to_string(), manifest),
        ("demand".to_string(), demand),
        ("status".to_string(), status),
        ("supervisor".to_string(), supervisor),
        ("link".to_string(), link),
        ("monitor".to_string(), monitor),
        ("restart-policy".to_string(), restart),
        ("restart-decision-pass".to_string(), decision(Some(&manifest_ref), &restart_ref)),
        ("cleanup-pass".to_string(), cleanup(Some(&manifest_ref))),
        ("restart-decision-deny".to_string(), decision(None, &restart_ref)),
        ("lifecycle-deny".to_string(), bare_lifecycle("start", "deny", "missing manifest")),
        ("cleanup-deny".to_string(), cleanup(None)),
        ("manifest-no-deps".to_string(), service_manifest_value(&no_deps).expect("no-deps manifest")),
        ("lifecycle-secret".to_string(), bare_lifecycle("fail", "diagnostic", "<secret do-not-render>")),
    ];
    let states = [
        "demanded", "waiting", "starting", "ready", "degraded", "failed", "stopped",
    ];
    let statuses = states
        .iter()
        .map(|state| (format!("status-{state}"), status_record(&manifest_ref, "", Some(state))));
    values.extend(statuses);
    values
}
