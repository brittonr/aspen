#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum OpsVoucherRole {
    ComponentPlan,
    ComponentReceipt,
    Observation,
    Divergence,
    Reconciliation,
}

impl OpsVoucherRole {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ComponentPlan => "component-plan",
            Self::ComponentReceipt => "component-receipt",
            Self::Observation => "observation",
            Self::Divergence => "divergence",
            Self::Reconciliation => "reconciliation",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum OpsComponentCompletionState {
    Planned,
    Complete,
    Blocked,
    Unknown,
}

impl OpsComponentCompletionState {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Planned => "planned",
            Self::Complete => "complete",
            Self::Blocked => "blocked",
            Self::Unknown => "unknown",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpsVoucherLink {
    pub operation_id: String,
    pub kind: super::OpsOperationKind,
    pub owner: super::OpsComponentOwner,
    pub role: OpsVoucherRole,
    pub component_ref: String,
    pub state: OpsComponentCompletionState,
    pub sensitive_material_present: bool,
    pub claims_authority: bool,
    pub claims_deletion_authority: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum OpsWorkflowCompletionState {
    Planned,
    Partial,
    Complete,
    Blocked,
    Unknown,
}

impl OpsWorkflowCompletionState {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Planned => "planned",
            Self::Partial => "partial",
            Self::Complete => "complete",
            Self::Blocked => "blocked",
            Self::Unknown => "unknown",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpsWorkflowVoucher {
    pub schema: &'static str,
    pub receipt_ref: String,
    pub plan_ref: String,
    pub links: Vec<OpsVoucherLink>,
    pub completion: OpsWorkflowCompletionState,
    pub first_blocker: Option<super::OpsWorkflowBlocker>,
    pub non_claims: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpsWorkflowSummary {
    pub schema: &'static str,
    pub summary_ref: String,
    pub plan_ref: String,
    pub completion: OpsWorkflowCompletionState,
    pub operation_count: usize,
    pub linked_receipt_count: usize,
    pub first_blocker: Option<super::OpsWorkflowBlocker>,
    pub non_claims: Vec<String>,
}
