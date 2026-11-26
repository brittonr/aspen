//! Fixtures shared by the kernel tests.

use alloc::collections::BTreeMap;

use molten_preserves_core::identity::ContentRef;

use crate::placement::CapacityEvidence;
use crate::placement::PlacementRequest;
use crate::placement::ResourceAmounts;
use crate::reconcile::ReconcileInput;
use crate::records::DeletionGateInput;
use crate::records::ResourceMetadata;
use crate::records::ResourceRecord;
use crate::watch::RevisionCursor;
use crate::watch::WatchEvent;
use crate::watch::WatchEventKind;

/// A canonical content ref unique to `label`.
pub(super) fn ref_for(label: &str) -> String {
    ContentRef::of_bytes(label.as_bytes()).into_string()
}

pub(super) fn empty_metadata() -> ResourceMetadata {
    ResourceMetadata {
        labels: BTreeMap::new(),
        annotations: BTreeMap::new(),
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

pub(super) fn watch_event(generation: u64, prior: u64, next: u64, body: &str) -> WatchEvent {
    WatchEvent {
        resource_ref: ref_for("resource"),
        resource_type: "molten.test.v1".to_string(),
        scope_ref: ref_for("scope"),
        generation,
        kind: WatchEventKind::Modified,
        prior_cursor: RevisionCursor::new(prior),
        next_cursor: RevisionCursor::new(next),
        admission_receipt_refs: Vec::new(),
        selector_refs: Vec::new(),
        observer_authority_refs: Vec::new(),
        event_body_ref: ref_for(body),
        evidence_refs: Vec::new(),
    }
}

pub(super) fn amounts(cpu_millis: u64, memory_bytes: u64) -> ResourceAmounts {
    ResourceAmounts {
        cpu_millis,
        memory_bytes,
        storage_bytes: 0,
        network_mbps: 0,
    }
}

pub(super) fn capacity(cpu_millis: u64, memory_bytes: u64) -> CapacityEvidence {
    CapacityEvidence {
        target_ref: ref_for("target"),
        available_cpu_millis: cpu_millis,
        available_memory_bytes: memory_bytes,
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
