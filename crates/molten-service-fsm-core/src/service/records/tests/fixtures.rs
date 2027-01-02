//! The shell's service record fixtures, ported onto `PackedValue`.

use molten_preserves_core::build::*;
use molten_preserves_core::model::*;

use super::super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

pub(super) fn test_ref(label: &str) -> String {
    content_ref_from_bytes(label.as_bytes())
}

pub(super) fn manifest_input() -> UnitManifestInput {
    UnitManifestInput {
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

pub(super) struct Primary {
    pub(super) manifest: PackedValue,
    pub(super) manifest_ref: String,
    pub(super) demand: PackedValue,
    pub(super) status: PackedValue,
    pub(super) status_ref: String,
}

pub(super) struct Aux {
    pub(super) supervisor: PackedValue,
    pub(super) link: PackedValue,
    pub(super) monitor: PackedValue,
    pub(super) monitor_ref: String,
    pub(super) restart: PackedValue,
    pub(super) restart_ref: String,
}

pub(super) struct Receipts {
    pub(super) decision: PackedValue,
    pub(super) lifecycle: PackedValue,
    pub(super) cleanup: PackedValue,
}

pub(super) fn base() -> Primary {
    let manifest = unit_manifest_value(&manifest_input()).expect("manifest");
    let manifest_ref = canonical_hash(&manifest);
    let demand = unit_demand_value(&UnitDemandInput {
        demand_id: "demand:web".to_string(),
        service_id: "svc:web".to_string(),
        requester_ref: test_ref("requester"),
        manifest_ref: Some(manifest_ref.clone()),
        policy_refs: vec![test_ref("policy")],
    })
    .expect("demand");
    let demand_ref = canonical_hash(&demand);
    let status = unit_status_value(&UnitStatusInput {
        service_id: "svc:web".to_string(),
        state: "ready".to_string(),
        manifest_ref: Some(manifest_ref.clone()),
        demand_refs: vec![demand_ref],
        dependency_status_refs: vec![test_ref("dep-status")],
        readiness_assertion_refs: vec![test_ref("ready")],
        failure_refs: Vec::new(),
        restart_count: 0,
        monitor_refs: Vec::new(),
        replay_refs: vec![test_ref("replay")],
    })
    .expect("status");
    let status_ref = canonical_hash(&status);
    assert!(!manifest_ref.is_empty());
    assert!(!status_ref.is_empty());
    Primary {
        manifest,
        manifest_ref,
        demand,
        status,
        status_ref,
    }
}

pub(super) fn aux() -> Aux {
    let supervisor = unit_supervisor_value(&UnitSupervisorInput {
        supervisor_id: "supervisor:web".to_string(),
        service_ids: vec!["svc:web".to_string()],
        link_refs: vec![test_ref("link")],
        monitor_refs: vec![test_ref("monitor")],
        policy_refs: vec![test_ref("policy")],
    })
    .expect("supervisor");
    let link = unit_link_value(&UnitLinkInput {
        supervisor_id: "supervisor:web".to_string(),
        parent_service_id: "svc:web".to_string(),
        child_service_id: "svc:web".to_string(),
        propagation: "restart".to_string(),
        policy_refs: vec![test_ref("policy")],
    })
    .expect("link");
    let monitor = unit_monitor_value(&UnitMonitorInput {
        monitor_id: "monitor:web".to_string(),
        service_id: "svc:web".to_string(),
        observer_ref: test_ref("observer"),
        notification_policy: "failure".to_string(),
        policy_refs: vec![test_ref("policy")],
    })
    .expect("monitor");
    let monitor_ref = canonical_hash(&monitor);
    let restart = unit_restart_policy_value(&UnitRestartPolicyInput {
        policy_id: "restart:web".to_string(),
        max_attempts: 2,
        window_steps: 10,
        backoff_steps: 1,
        resource_refs: vec![test_ref("resource")],
    })
    .expect("restart policy");
    let restart_ref = canonical_hash(&restart);
    assert!(!monitor_ref.is_empty());
    assert!(!restart_ref.is_empty());
    Aux {
        supervisor,
        link,
        monitor,
        monitor_ref,
        restart,
        restart_ref,
    }
}

fn decision(core: &Primary, aux: &Aux) -> PackedValue {
    unit_restart_decision_value(&UnitRestartDecisionInput {
        decision: "pass".to_string(),
        service_id: "svc:web".to_string(),
        manifest_ref: Some(core.manifest_ref.clone()),
        policy_ref: aux.restart_ref.clone(),
        attempt: 1,
        max_attempts: 2,
        window_step: 0,
        backoff_slot: 0,
        prior_lifecycle_refs: vec![test_ref("prior")],
        authority_refs: vec![test_ref("authority")],
        resource_refs: vec![test_ref("resource")],
        diagnostics: Vec::new(),
    })
    .expect("restart decision")
}

fn lifecycle(core: &Primary, aux: &Aux) -> PackedValue {
    unit_lifecycle_receipt_value(&UnitLifecycleReceiptInput {
        operation: "ready".to_string(),
        decision: "pass".to_string(),
        service_id: "svc:web".to_string(),
        manifest_ref: Some(core.manifest_ref.clone()),
        status_ref: Some(core.status_ref.clone()),
        authority_refs: vec![test_ref("authority-receipt")],
        resource_refs: vec![test_ref("resource-receipt")],
        effect_profile_refs: vec![test_ref("effect")],
        supervision_refs: vec![aux.monitor_ref.clone()],
        diagnostics: Vec::new(),
    })
    .expect("lifecycle")
}

fn cleanup(core: &Primary) -> PackedValue {
    unit_cleanup_receipt_value(&UnitCleanupReceiptInput {
        decision: "pass".to_string(),
        service_id: "svc:web".to_string(),
        manifest_ref: Some(core.manifest_ref.clone()),
        authority_refs: vec![test_ref("authority")],
        owned_assertion_refs: vec![test_ref("owned")],
        observer_refs: vec![test_ref("observer")],
        live_ref_refs: vec![test_ref("live")],
        exposed_ref_refs: vec![test_ref("exposed")],
        pending_effect_refs: vec![test_ref("effect")],
        retraction_refs: vec![test_ref("retraction")],
        revocation_refs: vec![test_ref("revocation")],
        retention_refs: vec![test_ref("retention")],
        diagnostics: Vec::new(),
    })
    .expect("cleanup")
}

pub(super) fn receipts(core: &Primary, aux: &Aux) -> Receipts {
    Receipts {
        decision: decision(core, aux),
        lifecycle: lifecycle(core, aux),
        cleanup: cleanup(core),
    }
}

/// Every pass-form record the shell's tests built, in one list.
pub(super) fn case() -> Vec<PackedValue> {
    let core = base();
    let aux = aux();
    let receipts = receipts(&core, &aux);
    vec![
        core.manifest,
        core.demand,
        core.status,
        aux.supervisor,
        aux.link,
        aux.monitor,
        aux.restart,
        receipts.decision,
        receipts.lifecycle,
        receipts.cleanup,
    ]
}
