type IoValue = preserves::IOValue;

type Value<T> = preserves::Value<T>;
type MoltenError = crate::error::Failure;
type Result<T> = crate::error::Result<T>;
type ProjectionOutcome = molten_protocol_session_core::choreography::projection::Outcome;

const PROTOCOL_ENDPOINT_SCHEMA: &str = crate::preserves_rail::PROTOCOL_ENDPOINT_SCHEMA;
const PROTOCOL_INSTALL_RECEIPT_SCHEMA: &str = crate::preserves_rail::PROTOCOL_INSTALL_RECEIPT_SCHEMA;
const PROTOCOL_LOCAL_STATE_SCHEMA: &str = crate::preserves_rail::PROTOCOL_LOCAL_STATE_SCHEMA;
const PROTOCOL_MANIFEST_SCHEMA: &str = crate::preserves_rail::PROTOCOL_MANIFEST_SCHEMA;
const PROTOCOL_MESSAGE_SCHEMA: &str = crate::preserves_rail::PROTOCOL_MESSAGE_SCHEMA;
const PROTOCOL_OPERATION_RECEIPT_SCHEMA: &str = crate::preserves_rail::PROTOCOL_OPERATION_RECEIPT_SCHEMA;
const PROTOCOL_SESSION_GATE_RECEIPT_SCHEMA: &str = crate::preserves_rail::PROTOCOL_SESSION_GATE_RECEIPT_SCHEMA;
const PROTOCOL_SESSION_STATE_SCHEMA: &str = crate::preserves_rail::PROTOCOL_SESSION_STATE_SCHEMA;

fn canonical_hash(value: &IoValue) -> Result<String> {
    crate::preserves_rail::canonical_hash(value)
}

fn record(label: &'static str, fields: Vec<IoValue>) -> IoValue {
    crate::preserves_rail::record(label, fields)
}

fn sequence(values: Vec<IoValue>) -> IoValue {
    crate::preserves_rail::sequence(values)
}

fn string(value: &str) -> IoValue {
    crate::preserves_rail::string(value)
}

fn u64_value(value: u64) -> IoValue {
    crate::preserves_rail::u64_value(value)
}

fn value_to_iovalue(value: &Value<IoValue>) -> IoValue {
    crate::preserves_rail::value_to_iovalue(value)
}

const MAX_PROTOCOL_ITEMS: usize = molten_protocol_session_core::rules::MAX_PROTOCOL_ITEMS;
const MAX_PROTOCOL_STEPS: usize = molten_protocol_session_core::rules::MAX_PROTOCOL_STEPS;
const PROTOCOL_TRANSITION_UNSUPPORTED_OPERATION: &str = "unsupported protocol endpoint operation";
const PROTOCOL_TRANSITION_SEND_EXPECTED: &str = "endpoint does not expect send";
const PROTOCOL_TRANSITION_RECEIVE_EXPECTED: &str = "endpoint does not expect receive";
const PROTOCOL_TRANSITION_BRANCH_EXPECTED: &str = "endpoint does not expect internal choice";
const PROTOCOL_TRANSITION_OFFER_EXPECTED: &str = "endpoint does not expect offer";
const PROTOCOL_TRANSITION_SEND_MISMATCH: &str = "send does not match projected action";
const PROTOCOL_TRANSITION_RECEIVE_MISMATCH: &str = "message does not match projected receive action";
const PROTOCOL_TRANSITION_BRANCH_MISSING: &str = "branch label is not offered by projected state";
const PROTOCOL_TRANSITION_OFFER_MISSING: &str = "offer label is not projected";
const PROTOCOL_TRANSITION_MESSAGE_MISSING: &str = "protocol receive transition requires message evidence";
const PROTOCOL_TRANSITION_NEXT_BINDING: &str = "protocol transition next state binding mismatch";
const PROTOCOL_TRANSITION_NEXT_SEQUENCE: &str = "protocol transition next sequence is not prior+1";
const PROTOCOL_TRANSITION_NEXT_STATE: &str = "protocol transition next local state mismatch";
const PROTOCOL_TRANSITION_SEEN_MESSAGES: &str = "protocol transition seen message refs mismatch";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProtocolManifestInput {
    pub protocol_id: String,
    pub roles: Vec<String>,
    pub labels: Vec<String>,
    pub payloads: Vec<ProtocolPayloadInput>,
    pub global: IoValue,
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
    pub payloads: Vec<ProtocolPayload>,
    pub global: ProtocolGlobal,
    pub global_value: IoValue,
    pub policy_refs: Vec<String>,
    pub capability_refs: Vec<String>,
    pub resource_refs: Vec<String>,
    pub value: IoValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProtocolEndpoint {
    pub endpoint_ref: String,
    pub protocol_ref: String,
    pub role: String,
    pub role_id: u32,
    pub local_state: ProtocolLocalState,
    pub value: IoValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProtocolInstallReceipt {
    pub receipt_ref: String,
    pub decision: String,
    pub manifest: ProtocolManifest,
    pub registries: ProtocolRegistries,
    pub endpoints: Vec<ProtocolEndpoint>,
    pub diagnostics: Vec<String>,
    pub value: IoValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProtocolSessionStateInput {
    pub protocol_ref: String,
    pub session_id: String,
    pub role: String,
    pub sequence: u64,
    pub endpoint: IoValue,
    pub local_state: IoValue,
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
    pub value: IoValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProtocolMessageInput {
    pub protocol_ref: String,
    pub session_id: String,
    pub from_role: String,
    pub to_role: String,
    pub label: String,
    pub payload_tag: String,
    pub body_or_ref: IoValue,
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
    pub body_or_ref: IoValue,
    pub sequence: u64,
    pub evidence_refs: Vec<String>,
    pub value: IoValue,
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
    pub value: IoValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProtocolSessionGateInput {
    pub install_receipt: IoValue,
    pub initial_states: Vec<IoValue>,
    pub operation_receipts: Vec<IoValue>,
    pub messages: Vec<IoValue>,
    pub next_states: Vec<IoValue>,
}
