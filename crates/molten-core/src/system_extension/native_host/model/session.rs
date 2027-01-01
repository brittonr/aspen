#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

// r[impl molten.system_extension.native_host.durability]
// r[impl molten.system_extension.native_host.semantic_state]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuestInstanceRecord {
    pub schema: String,
    pub instance_id: String,
    pub extension_id: String,
    pub service_id: String,
    pub manifest_ref: String,
    pub executable_ref: String,
    pub profile_ref: String,
    pub state_schema_ref: String,
    pub lifecycle: super::super::super::LifecycleState,
    pub usage: super::super::super::ResourceUsage,
    pub callback_sequence: u64,
    pub event_sequence: u64,
    pub state_ref: Option<String>,
    pub checkpoint_ref: Option<String>,
    pub unresolved: Vec<super::charter::GuestOperationRecord>,
    pub completed_operations: Vec<super::charter::GuestOperationRecord>,
    pub completed_operation_refs: Vec<String>,
    pub evidence_refs: Vec<String>,
    pub is_accepting_ingress: bool,
}

// r[impl molten.system_extension.native_host.value_materialization]
// r[impl molten.system_extension.native_host.value_publication]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuestCallbackValue {
    pub value_ref: String,
    pub bytes: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuestIngressEnvelope {
    pub schema: String,
    pub request_ref: String,
    pub endpoint_ref: String,
    pub peer_ref: String,
    pub service_id: String,
    pub manifest_ref: String,
    pub generation: super::super::super::Generation,
    pub authority_ref: String,
    pub policy_ref: String,
    pub resource_ref: String,
    pub transport_profile_ref: String,
    pub alpn: String,
    pub framing: String,
    pub payload: GuestCallbackValue,
    pub accounted_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuestIngressAdmission {
    pub request_ref: String,
    pub generation: super::super::super::Generation,
    pub acknowledgement_ref: String,
}

// r[impl molten.system_extension.native_host.effects]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuestEffectCompletionInput {
    pub completion_ref: String,
    pub effect_ref: String,
    pub operation_ref: String,
    pub port_binding_ref: String,
    pub generation: super::super::super::Generation,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuestCompletionCallbackPlan {
    pub completion_ref: String,
    pub payload_ref: String,
    pub generation: super::super::super::Generation,
}
