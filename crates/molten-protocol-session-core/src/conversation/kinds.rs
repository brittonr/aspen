//! The protocol artifacts and operation inputs, each carrying its canonical packed value.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
type Value = molten_preserves_core::model::PackedValue;
type LocalState = crate::choreography::endpoint::LocalState;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExchangeManifestInput {
    pub protocol_id: String,
    pub roles: Vec<String>,
    pub labels: Vec<String>,
    pub payloads: Vec<crate::manifest::PayloadInput>,
    pub global: Value,
    pub policy_refs: Vec<String>,
    pub capability_refs: Vec<String>,
    pub resource_refs: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExchangeManifest {
    pub manifest_ref: String,
    pub protocol_id: String,
    pub roles: Vec<String>,
    pub labels: Vec<String>,
    pub payloads: Vec<crate::manifest::PayloadSpec>,
    pub global: crate::manifest::GlobalScript,
    pub global_value: Value,
    pub policy_refs: Vec<String>,
    pub capability_refs: Vec<String>,
    pub resource_refs: Vec<String>,
    pub value: Value,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoleProjection {
    pub endpoint_ref: String,
    pub protocol_ref: String,
    pub role: String,
    pub role_id: u32,
    pub local_state: LocalState,
    pub value: Value,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstallReceipt {
    pub receipt_ref: String,
    pub decision: String,
    pub manifest: ExchangeManifest,
    pub registries: crate::manifest::SymbolRegistries,
    pub endpoints: Vec<RoleProjection>,
    pub diagnostics: Vec<String>,
    pub value: Value,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DialogStateInput {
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
pub struct DialogState {
    pub state_ref: String,
    pub protocol_ref: String,
    pub session_id: String,
    pub role: String,
    pub sequence: u64,
    pub endpoint: RoleProjection,
    pub local_state: LocalState,
    pub seen_message_refs: Vec<String>,
    pub authority_refs: Vec<String>,
    pub resource_refs: Vec<String>,
    pub value: Value,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExchangeMessageInput {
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
pub struct ExchangeMessage {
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
pub struct OperationReceipt {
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

mod forms {
    #[cfg(not(test))]
    #[allow(unused_imports)]
    use crate::prelude::*;

    type LocalState = super::LocalState;
    type Value = super::Value;

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct LifecycleGateInput {
        pub install_receipt: Value,
        pub initial_states: Vec<Value>,
        pub operation_receipts: Vec<Value>,
        pub messages: Vec<Value>,
        pub next_states: Vec<Value>,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct LifecycleGate {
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
    pub struct LifecycleGateReceipt {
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
    pub struct OperationRun {
        pub decision: String,
        pub message: Option<super::ExchangeMessage>,
        pub next_state: Option<super::DialogState>,
        pub receipt: super::OperationReceipt,
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct EndpointTransitionInput<'a> {
        pub operation: &'a str,
        pub prior: &'a super::DialogState,
        pub peer: Option<&'a str>,
        pub label: &'a str,
        pub payload_tag: Option<&'a str>,
        pub message: Option<&'a super::ExchangeMessage>,
        pub next: Option<&'a super::DialogState>,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct EndpointTransitionDecision {
        pub decision: String,
        pub diagnostics: Vec<String>,
        pub next_local_state: Option<LocalState>,
        pub seen_message_refs: Vec<String>,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct SendStepInput {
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
    pub struct ReceiveStepInput {
        pub state: Value,
        pub message: Value,
        pub authority_refs: Vec<String>,
        pub resource_refs: Vec<String>,
        pub carrier_refs: Vec<String>,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct BranchOperationInput {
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
        pub install: super::InstallReceipt,
        pub initial_states: Vec<super::DialogState>,
        pub operations: Vec<OperationRun>,
    }
}

pub use self::forms::*;
