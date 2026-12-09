//! The protocol artifacts and operation inputs, each carrying its canonical packed value.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
type Value = molten_preserves_core::model::PackedValue;
type ProtocolLocalState = crate::choreography::endpoint::ProtocolLocalState;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProtocolManifestInput {
    pub protocol_id: String,
    pub roles: Vec<String>,
    pub labels: Vec<String>,
    pub payloads: Vec<crate::manifest::ProtocolPayloadInput>,
    pub global: Value,
    pub policy_refs: Vec<String>,
    pub capability_refs: Vec<String>,
    pub resource_refs: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProtocolManifest {
    pub manifest_ref: String,
    pub protocol_id: String,
    pub roles: Vec<String>,
    pub labels: Vec<String>,
    pub payloads: Vec<crate::manifest::ProtocolPayload>,
    pub global: crate::manifest::ProtocolGlobal,
    pub global_value: Value,
    pub policy_refs: Vec<String>,
    pub capability_refs: Vec<String>,
    pub resource_refs: Vec<String>,
    pub value: Value,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProtocolEndpoint {
    pub endpoint_ref: String,
    pub protocol_ref: String,
    pub role: String,
    pub role_id: u32,
    pub local_state: ProtocolLocalState,
    pub value: Value,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProtocolInstallReceipt {
    pub receipt_ref: String,
    pub decision: String,
    pub manifest: ProtocolManifest,
    pub registries: crate::manifest::ProtocolRegistries,
    pub endpoints: Vec<ProtocolEndpoint>,
    pub diagnostics: Vec<String>,
    pub value: Value,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProtocolSessionStateInput {
    pub protocol_ref: String,
    pub session_id: String,
    pub role: String,
    pub sequence: u64,
    pub endpoint: Value,
    pub local_state: Value,
    pub seen_message_refs: Vec<String>,
    pub authority_refs: Vec<String>,
    pub resource_refs: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProtocolSessionState {
    pub state_ref: String,
    pub protocol_ref: String,
    pub session_id: String,
    pub role: String,
    pub sequence: u64,
    pub endpoint: ProtocolEndpoint,
    pub local_state: ProtocolLocalState,
    pub seen_message_refs: Vec<String>,
    pub authority_refs: Vec<String>,
    pub resource_refs: Vec<String>,
    pub value: Value,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProtocolMessageInput {
    pub protocol_ref: String,
    pub session_id: String,
    pub from_role: String,
    pub to_role: String,
    pub label: String,
    pub payload_tag: String,
    pub body_or_ref: Value,
    pub sequence: u64,
    pub evidence_refs: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProtocolMessage {
    pub message_ref: String,
    pub protocol_ref: String,
    pub session_id: String,
    pub from_role: String,
    pub to_role: String,
    pub label: String,
    pub payload_tag: String,
    pub body_or_ref: Value,
    pub sequence: u64,
    pub evidence_refs: Vec<String>,
    pub value: Value,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProtocolOperationReceipt {
    pub receipt_ref: String,
    pub operation: String,
    pub decision: String,
    pub protocol_ref: String,
    pub session_id: String,
    pub role: String,
    pub prior_state_ref: String,
    pub message_ref: Option<String>,
    pub next_state_ref: Option<String>,
    pub sequence: u64,
    pub authority_refs: Vec<String>,
    pub resource_refs: Vec<String>,
    pub carrier_refs: Vec<String>,
    pub diagnostics: Vec<String>,
    pub value: Value,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProtocolSessionGateInput {
    pub install_receipt: Value,
    pub initial_states: Vec<Value>,
    pub operation_receipts: Vec<Value>,
    pub messages: Vec<Value>,
    pub next_states: Vec<Value>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProtocolSessionGate {
    pub receipt_ref: String,
    pub decision: String,
    pub install_ref: String,
    pub protocol_ref: String,
    pub session_ids: Vec<String>,
    pub initial_state_count: usize,
    pub operation_count: usize,
    pub message_count: usize,
    pub final_state_count: usize,
    pub diagnostics: Vec<String>,
    pub value: Value,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProtocolSessionGateReceipt {
    pub receipt_ref: String,
    pub decision: String,
    pub install_ref: String,
    pub protocol_ref: String,
    pub session_ids: Vec<String>,
    pub initial_state_refs: Vec<String>,
    pub operation_refs: Vec<String>,
    pub message_refs: Vec<String>,
    pub final_state_refs: Vec<String>,
    pub diagnostics: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProtocolOperationRun {
    pub decision: String,
    pub message: Option<ProtocolMessage>,
    pub next_state: Option<ProtocolSessionState>,
    pub receipt: ProtocolOperationReceipt,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProtocolEndpointTransitionInput<'a> {
    pub operation: &'a str,
    pub prior: &'a ProtocolSessionState,
    pub peer: Option<&'a str>,
    pub label: &'a str,
    pub payload_tag: Option<&'a str>,
    pub message: Option<&'a ProtocolMessage>,
    pub next: Option<&'a ProtocolSessionState>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProtocolEndpointTransitionDecision {
    pub decision: String,
    pub diagnostics: Vec<String>,
    pub next_local_state: Option<ProtocolLocalState>,
    pub seen_message_refs: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProtocolSendInput {
    pub state: Value,
    pub to_role: String,
    pub label: String,
    pub payload_tag: String,
    pub body_or_ref: Value,
    pub authority_refs: Vec<String>,
    pub resource_refs: Vec<String>,
    pub evidence_refs: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProtocolReceiveInput {
    pub state: Value,
    pub message: Value,
    pub authority_refs: Vec<String>,
    pub resource_refs: Vec<String>,
    pub carrier_refs: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProtocolBranchOperationInput {
    pub state: Value,
    pub label: String,
    pub authority_refs: Vec<String>,
    pub resource_refs: Vec<String>,
    pub carrier_refs: Vec<String>,
}

/// The canonical request-response fixture: its manifest, install, initial states, and the four
/// operations that carry one request and one response.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RequestResponseLifecycle {
    pub manifest_value: Value,
    pub install: ProtocolInstallReceipt,
    pub initial_states: Vec<ProtocolSessionState>,
    pub operations: Vec<ProtocolOperationRun>,
}
