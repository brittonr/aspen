#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuestDaemonProfile {
    pub schema: String,
    pub profile_id: String,
    pub profile_ref: String,
    pub execution_profile_ref: String,
    pub transport_profile_ref: String,
    pub alpn: String,
    pub framing: String,
    pub max_callback_input_bytes: u64,
    pub max_callback_output_bytes: u64,
    pub max_diagnostic_bytes: u64,
    pub max_materialized_value_bytes: u64,
    pub max_instances: usize,
    pub max_unresolved_operations: usize,
    pub max_port_bindings: usize,
    pub max_policy_refs: usize,
    pub max_materialized_values: usize,
    pub is_local_live_pilot: bool,
    pub requires_materialized_values: bool,
    pub non_claims: Vec<super::schemas::GuestDaemonNonClaim>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdmittedGuestDaemonProfile {
    pub profile: GuestDaemonProfile,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuestExecutableEvidence {
    pub schema: String,
    pub executable_ref: String,
    pub executable_bytes_ref: String,
    pub artifact_kind_ref: String,
    pub target_ref: String,
    pub dependency_closure_ref: String,
    pub materialization_ref: String,
    pub provenance_ref: String,
    pub source_gate_ref: String,
    pub policy_ref: String,
    pub authority_ref: String,
    pub resource_ref: String,
    pub execution_profile_ref: String,
    pub manifest_ref: String,
    pub state_schema_ref: String,
    pub port_binding_refs: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdmittedGuestExecutable {
    pub executable: GuestExecutableEvidence,
    pub profile_ref: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum GuestOperationKind {
    Callback,
    Effect,
    Ingress,
    ValuePublication,
}

impl GuestOperationKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Callback => "callback",
            Self::Effect => "effect",
            Self::Ingress => "ingress",
            Self::ValuePublication => "value-publication",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum GuestOperationState {
    IntentCommitted,
    Started,
    Terminal,
    Unknown,
    Stale,
}

impl GuestOperationState {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::IntentCommitted => "intent-committed",
            Self::Started => "started",
            Self::Terminal => "terminal",
            Self::Unknown => "unknown",
            Self::Stale => "stale",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuestOperationRecord {
    pub schema: String,
    pub operation_ref: String,
    pub parent_ref: String,
    pub kind: GuestOperationKind,
    pub generation: super::super::super::Generation,
    pub state: GuestOperationState,
    pub terminal_ref: Option<String>,
    pub is_retry_permitted: bool,
}
