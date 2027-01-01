//! Parsed service records, each with its `blake3:` identity and canonical value.

use molten_preserves_core::model::*;

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnitManifest {
    pub manifest_ref: String,
    pub service_id: String,
    pub owner_authority_ref: String,
    pub target_ref: String,
    pub dependencies: Vec<String>,
    pub provided_assertion_refs: Vec<String>,
    pub restart_policy_ref: String,
    pub policy_refs: Vec<String>,
    pub resource_refs: Vec<String>,
    pub effect_profile_refs: Vec<String>,
    pub value: PackedValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnitDemand {
    pub demand_ref: String,
    pub demand_id: String,
    pub service_id: String,
    pub requester_ref: String,
    pub manifest_ref: Option<String>,
    pub policy_refs: Vec<String>,
    pub value: PackedValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnitStatus {
    pub status_ref: String,
    pub service_id: String,
    pub state: String,
    pub manifest_ref: Option<String>,
    pub demand_refs: Vec<String>,
    pub dependency_status_refs: Vec<String>,
    pub readiness_assertion_refs: Vec<String>,
    pub failure_refs: Vec<String>,
    pub restart_count: u64,
    pub monitor_refs: Vec<String>,
    pub replay_refs: Vec<String>,
    pub value: PackedValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnitSupervisor {
    pub supervisor_ref: String,
    pub supervisor_id: String,
    pub service_ids: Vec<String>,
    pub link_refs: Vec<String>,
    pub monitor_refs: Vec<String>,
    pub policy_refs: Vec<String>,
    pub value: PackedValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnitLink {
    pub link_ref: String,
    pub supervisor_id: String,
    pub parent_service_id: String,
    pub child_service_id: String,
    pub propagation: String,
    pub policy_refs: Vec<String>,
    pub value: PackedValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnitMonitor {
    pub monitor_ref: String,
    pub monitor_id: String,
    pub service_id: String,
    pub observer_ref: String,
    pub notification_policy: String,
    pub policy_refs: Vec<String>,
    pub value: PackedValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnitRestartPolicy {
    pub policy_ref: String,
    pub policy_id: String,
    pub max_attempts: u64,
    pub window_steps: u64,
    pub backoff_steps: u64,
    pub resource_refs: Vec<String>,
    pub value: PackedValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnitRestartDecision {
    pub decision_ref: String,
    pub decision: String,
    pub service_id: String,
    pub manifest_ref: Option<String>,
    pub policy_ref: String,
    pub attempt: u64,
    pub max_attempts: u64,
    pub window_step: u64,
    pub backoff_slot: u64,
    pub prior_lifecycle_refs: Vec<String>,
    pub authority_refs: Vec<String>,
    pub resource_refs: Vec<String>,
    pub diagnostics: Vec<String>,
    pub value: PackedValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnitLifecycleReceipt {
    pub receipt_ref: String,
    pub operation: String,
    pub decision: String,
    pub service_id: String,
    pub manifest_ref: Option<String>,
    pub status_ref: Option<String>,
    pub authority_refs: Vec<String>,
    pub resource_refs: Vec<String>,
    pub effect_profile_refs: Vec<String>,
    pub supervision_refs: Vec<String>,
    pub diagnostics: Vec<String>,
    pub value: PackedValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnitCleanupReceipt {
    pub receipt_ref: String,
    pub decision: String,
    pub service_id: String,
    pub manifest_ref: Option<String>,
    pub authority_refs: Vec<String>,
    pub owned_assertion_refs: Vec<String>,
    pub observer_refs: Vec<String>,
    pub live_ref_refs: Vec<String>,
    pub exposed_ref_refs: Vec<String>,
    pub pending_effect_refs: Vec<String>,
    pub retraction_refs: Vec<String>,
    pub revocation_refs: Vec<String>,
    pub retention_refs: Vec<String>,
    pub diagnostics: Vec<String>,
    pub value: PackedValue,
}

/// Any one service record, as [`super::parse_unit_record`] classifies it.
#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum UnitRecord {
    Manifest(UnitManifest),
    Demand(UnitDemand),
    Status(UnitStatus),
    Supervisor(UnitSupervisor),
    Link(UnitLink),
    Monitor(UnitMonitor),
    RestartPolicy(UnitRestartPolicy),
    RestartDecision(UnitRestartDecision),
    LifecycleReceipt(UnitLifecycleReceipt),
    CleanupReceipt(UnitCleanupReceipt),
}
