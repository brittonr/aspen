//! Declarative resource record DTOs: identity, metadata, owner refs, status conditions, and
//! deletion gates.

/// Canonical resource identity components used to compute the stable resource ref.
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct ResourceIdentity {
    pub resource_type: String,
    pub scope_ref: String,
    pub scoped_name: String,
}

/// Canonical resource metadata with labels, annotations, owner refs, finalizers, and evidence refs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResourceMetadata {
    pub labels: alloc::collections::BTreeMap<String, String>,
    pub annotations: alloc::collections::BTreeMap<String, String>,
    pub owner_refs: Vec<OwnerRef>,
    pub finalizers: Vec<String>,
    pub evidence_refs: Vec<String>,
}

/// Owner reference for GC and deletion cascading.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct OwnerRef {
    pub resource_ref: String,
    pub resource_type: String,
    pub block_delete_on_deletion: bool,
}

/// Status condition with observed generation, type, status, reason, message, severity, and
/// evidence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatusCondition {
    pub observed_generation: u64,
    pub condition_type: String,
    pub status: ConditionStatus,
    pub reason: String,
    pub severity: ConditionSeverity,
    pub message: String,
    pub evidence_refs: Vec<String>,
    pub observed_state_ref: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum ConditionStatus {
    True,
    False,
    Unknown,
}

impl ConditionStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            ConditionStatus::True => "true",
            ConditionStatus::False => "false",
            ConditionStatus::Unknown => "unknown",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum ConditionSeverity {
    Info,
    Warning,
    Error,
    Critical,
}

impl ConditionSeverity {
    pub fn as_str(&self) -> &'static str {
        match self {
            ConditionSeverity::Info => "info",
            ConditionSeverity::Warning => "warning",
            ConditionSeverity::Error => "error",
            ConditionSeverity::Critical => "critical",
        }
    }
}

/// Canonical declarative resource record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResourceRecord {
    pub resource_type: String,
    pub resource_ref: String,
    pub scope_ref: String,
    pub name: String,
    pub generation: u64,
    pub desired_ref: String,
    pub observed_ref: Option<String>,
    pub metadata: ResourceMetadata,
    pub evidence_refs: Vec<String>,
}

/// Deletion gate input for owner refs, finalizers, pins, retention, and authority.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeletionGateInput {
    pub resource_ref: String,
    pub owner_refs: Vec<OwnerRef>,
    pub finalizers: Vec<String>,
    pub finalizer_cleanup_receipts: Vec<String>,
    pub live_owner_refs: Vec<String>,
    pub pin_refs: Vec<String>,
    pub retention_policy_refs: Vec<String>,
    pub deletion_authority_refs: Vec<String>,
}

/// Deletion gate decision.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeletionDecision {
    pub decision: String,
    pub diagnostics: Vec<String>,
    pub cleared_blockers: Vec<String>,
    pub unresolved_blockers: Vec<String>,
}
