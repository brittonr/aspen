//! Fixtures shared by the kernel tests.

use crate::controllers::*;
use crate::informers::*;
use crate::records::*;
use crate::scheduling::*;

/// A canonical content ref unique to `label`.
pub(super) fn ref_for(label: &str) -> String {
    molten_preserves_core::build::content_ref_from_bytes(label.as_bytes())
}

pub(super) fn empty_metadata() -> ResourceMetadata {
    ResourceMetadata {
        labels: alloc::collections::BTreeMap::new(),
        annotations: alloc::collections::BTreeMap::new(),
        owner_refs: Vec::new(),
        finalizers: Vec::new(),
        evidence_refs: Vec::new(),
    }
}

pub(super) fn sample_record() -> ResourceRecord {
    ResourceRecord {
        resource_type: "molten.test.service.v1".to_string(),
        resource_ref: ref_for("resource"),
        scope_ref: ref_for("scope"),
        name: "my-service".to_string(),
        generation: 1,
        desired_ref: ref_for("desired"),
        observed_ref: None,
        metadata: empty_metadata(),
        evidence_refs: Vec::new(),
    }
}

/// A deletion gate with deletion authority and no blockers.
pub(super) fn clear_gate() -> DeletionGateInput {
    DeletionGateInput {
        resource_ref: ref_for("resource"),
        owner_refs: Vec::new(),
        finalizers: Vec::new(),
        finalizer_cleanup_receipts: Vec::new(),
        live_owner_refs: Vec::new(),
        pin_refs: Vec::new(),
        retention_policy_refs: Vec::new(),
        deletion_authority_refs: vec![ref_for("auth")],
    }
}

pub(super) struct WatchEventSpec<'a> {
    pub(super) generation: u64,
    pub(super) prior: u64,
    pub(super) next: u64,
    pub(super) body: &'a str,
}

#[derive(Clone, Copy)]
pub(super) struct CpuMem {
    pub(super) cpu_millis: u64,
    pub(super) memory_bytes: u64,
}

pub(super) fn watch_event(spec: WatchEventSpec<'_>) -> WatchEvent {
    WatchEvent {
        resource_ref: ref_for("resource"),
        resource_type: "molten.test.v1".to_string(),
        scope_ref: ref_for("scope"),
        generation: spec.generation,
        kind: WatchEventKind::Modified,
        prior_cursor: RevisionCursor::new(spec.prior),
        next_cursor: RevisionCursor::new(spec.next),
        admission_receipt_refs: Vec::new(),
        selector_refs: Vec::new(),
        observer_authority_refs: Vec::new(),
        event_body_ref: ref_for(spec.body),
        evidence_refs: Vec::new(),
    }
}

pub(super) fn amounts(spec: CpuMem) -> ResourceAmounts {
    ResourceAmounts {
        cpu_millis: spec.cpu_millis,
        memory_bytes: spec.memory_bytes,
        storage_bytes: 0,
        network_mbps: 0,
    }
}

pub(super) fn capacity(spec: CpuMem) -> CapacityEvidence {
    CapacityEvidence {
        target_ref: ref_for("target"),
        available_cpu_millis: spec.cpu_millis,
        available_memory_bytes: spec.memory_bytes,
        available_storage_bytes: 0,
        available_network_mbps: 0,
        evidence_refs: vec![ref_for("capacity")],
    }
}

pub(super) fn placement_request(requests: ResourceAmounts, capacity: Option<CapacityEvidence>) -> PlacementRequest {
    PlacementRequest {
        workload_ref: ref_for("workload"),
        workload_type: "molten.test.actor.v1".to_string(),
        limits: requests.clone(),
        requests,
        quota_ref: ref_for("quota"),
        priority: 0,
        priority_policy_ref: None,
        constraints: Vec::new(),
        taints: Vec::new(),
        tolerations: Vec::new(),
        target_capacity_evidence: capacity,
        assignment_authority_ref: ref_for("auth"),
    }
}

pub(super) fn reconcile_input(desired: &str, observed: Option<&str>) -> ReconcileInput {
    ReconcileInput {
        resource_ref: ref_for("resource"),
        resource_type: "molten.test.v1".to_string(),
        generation: 1,
        desired_state_ref: ref_for(desired),
        observed_state_summary_ref: observed.map(ref_for),
        status_summary_ref: None,
        dependency_refs: Vec::new(),
        policy_refs: Vec::new(),
        authority_refs: Vec::new(),
        prior_plan_refs: Vec::new(),
        prior_effect_refs: Vec::new(),
        prior_status_refs: Vec::new(),
        retry_attempt: 0,
        backoff_profile: None,
    }
}
