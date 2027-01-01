//! Placement request, constraint, taint/toleration, and decision DTOs.

/// Placement request for a workload resource.
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlacementRequest {
    pub workload_ref: String,
    pub workload_type: String,
    pub requests: ResourceAmounts,
    pub limits: ResourceAmounts,
    pub quota_ref: String,
    pub priority: u64,
    pub priority_policy_ref: Option<String>,
    pub constraints: Vec<PlacementConstraint>,
    pub taints: Vec<Taint>,
    pub tolerations: Vec<Toleration>,
    pub target_capacity_evidence: Option<CapacityEvidence>,
    pub assignment_authority_ref: String,
}

/// Resource amounts for a placement request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResourceAmounts {
    pub cpu_millis: u64,
    pub memory_bytes: u64,
    pub storage_bytes: u64,
    pub network_mbps: u64,
}

/// Target capacity evidence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CapacityEvidence {
    pub target_ref: String,
    pub available_cpu_millis: u64,
    pub available_memory_bytes: u64,
    pub available_storage_bytes: u64,
    pub available_network_mbps: u64,
    pub evidence_refs: Vec<String>,
}

/// Placement constraint — must be satisfied for placement to pass.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlacementConstraint {
    pub kind: ConstraintKind,
    pub key: String,
    pub operator: ConstraintOperator,
    pub values: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum ConstraintKind {
    Required,
    Preferred,
    AntiAffinity,
}

impl ConstraintKind {
    pub fn as_str(self) -> &'static str {
        match self {
            ConstraintKind::Required => "required",
            ConstraintKind::Preferred => "preferred",
            ConstraintKind::AntiAffinity => "anti-affinity",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConstraintOperator {
    In,
    NotIn,
    Exists,
    DoesNotExist,
    Gt,
    Lt,
}

/// Taint on a target node/workload.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Taint {
    pub key: String,
    pub value: String,
    pub effect: TaintEffect,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum TaintEffect {
    NoSchedule,
    PreferNoSchedule,
    NoExecute,
}

impl TaintEffect {
    pub fn as_str(self) -> &'static str {
        match self {
            TaintEffect::NoSchedule => "no-schedule",
            TaintEffect::PreferNoSchedule => "prefer-no-schedule",
            TaintEffect::NoExecute => "no-execute",
        }
    }
}

/// Toleration matching a specific taint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Toleration {
    pub key: String,
    pub operator: TolerationOperator,
    pub value: Option<String>,
    pub effect: Option<TaintEffect>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum TolerationOperator {
    Equal,
    Exists,
}

/// Placement decision — pass, deny, or defer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlacementDecision {
    pub decision: String,
    pub target_ref: Option<String>,
    pub quota_consumed: Option<ResourceAmounts>,
    pub diagnostics: Vec<String>,
}
