//! Live remote-clearance workflow inputs: node state roots, Iroh tickets, and transport evidence.

#[derive(Debug, Clone, Copy)]
pub struct RemoteGcClearanceLiveLoopbackInput<'a, Root: ?Sized = std::path::Path> {
    pub root: &'a Root,
    pub requester_node_root: &'a std::path::Path,
    pub peer_node_root: &'a std::path::Path,
    pub requester_node_id: &'a str,
    pub peer_node_id: &'a str,
    pub topic: &'a str,
    pub request_sequence: u64,
    pub response_sequence: u64,
    pub requester_ref: &'a str,
    pub peer_ref: &'a str,
    pub object_ref: &'a str,
    pub object_kind: &'a str,
    pub retention_class: &'a str,
    pub action: &'a str,
    pub remote_ref: &'a str,
    pub policy_ref: &'a str,
    pub authority_ref: &'a str,
    pub retention_evidence_refs: &'a [String],
    pub response_evidence_refs: &'a [String],
    pub retained_refs: &'a [String],
    pub is_current: bool,
    pub revoked_refs: &'a [String],
    pub response_diagnostics: &'a [String],
    pub request_peer_bootstrap_refs: &'a [String],
    pub request_authority_refs: &'a [String],
    pub request_policy_refs: &'a [String],
    pub request_resource_refs: &'a [String],
    pub request_transport_evidence_refs: &'a [String],
    pub response_peer_bootstrap_refs: &'a [String],
    pub response_authority_refs: &'a [String],
    pub response_policy_refs: &'a [String],
    pub response_resource_refs: &'a [String],
    pub response_transport_evidence_refs: &'a [String],
}

#[derive(Debug, Clone, Copy)]
pub struct RemoteGcClearanceLiveRequestSendInput<'a, Root: ?Sized = std::path::Path> {
    pub root: &'a Root,
    pub requester_node_root: Option<&'a std::path::Path>,
    pub peer_ticket_value: &'a preserves::IOValue,
    pub requester_node_id: &'a str,
    pub peer_node_id: &'a str,
    pub topic: &'a str,
    pub sequence: u64,
    pub max_attempts: u64,
    pub join_timeout_ms: u64,
    pub requester_ref: &'a str,
    pub peer_ref: &'a str,
    pub object_ref: &'a str,
    pub object_kind: &'a str,
    pub retention_class: &'a str,
    pub action: &'a str,
    pub remote_ref: &'a str,
    pub policy_ref: &'a str,
    pub authority_ref: &'a str,
    pub retention_evidence_refs: &'a [String],
    pub peer_bootstrap_refs: &'a [String],
    pub authority_refs: &'a [String],
    pub policy_refs: &'a [String],
    pub resource_refs: &'a [String],
    pub transport_evidence_refs: &'a [String],
}

#[derive(Debug, Clone, Copy)]
pub struct RemoteGcClearanceLiveResponseSendInput<'a, Root: ?Sized = std::path::Path> {
    pub root: &'a Root,
    pub peer_node_root: Option<&'a std::path::Path>,
    pub requester_ticket_value: &'a preserves::IOValue,
    pub request_value: &'a dyn super::super::bridge::ArtifactValue,
    pub peer_node_id: &'a str,
    pub requester_node_id: &'a str,
    pub topic: &'a str,
    pub sequence: u64,
    pub max_attempts: u64,
    pub join_timeout_ms: u64,
    pub response_evidence_refs: &'a [String],
    pub retained_refs: &'a [String],
    pub is_current: bool,
    pub revoked_refs: &'a [String],
    pub response_diagnostics: &'a [String],
    pub peer_bootstrap_refs: &'a [String],
    pub authority_refs: &'a [String],
    pub policy_refs: &'a [String],
    pub resource_refs: &'a [String],
    pub transport_evidence_refs: &'a [String],
}

#[derive(Debug, Clone, Copy)]
pub struct RemoteGcClearanceLiveImportWorkflowInput<'a, Root: ?Sized = std::path::Path> {
    pub root: &'a Root,
    pub request_value: &'a dyn super::super::bridge::ArtifactValue,
    pub response_value: &'a dyn super::super::bridge::ArtifactValue,
    pub request_control_value: &'a preserves::IOValue,
    pub request_send_receipt_value: &'a preserves::IOValue,
    pub request_receive_receipt_value: &'a preserves::IOValue,
    pub request_ingress_ref: &'a str,
    pub response_control_value: &'a preserves::IOValue,
    pub response_send_receipt_value: &'a preserves::IOValue,
    pub response_receive_receipt_value: &'a preserves::IOValue,
    pub response_ingress_ref: &'a str,
    pub expected_peer_ref: Option<&'a str>,
    pub expected_remote_ref: Option<&'a str>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteGcClearanceLiveLoopback {
    pub request: molten_retention_core::peer::ask::RemoteGcClearanceRequest,
    pub response: molten_retention_core::peer::answer::RemoteGcClearanceResponse,
    pub import: molten_retention_core::peer::intake::RemoteGcClearanceImport,
    pub workflow: molten_retention_core::peer::relay::RemoteGcClearanceLiveWorkflow,
    pub request_publish_receipt_value: preserves::IOValue,
    pub request_receive_receipt_value: preserves::IOValue,
    pub response_publish_receipt_value: preserves::IOValue,
    pub response_receive_receipt_value: preserves::IOValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteGcClearanceLiveRequestSend {
    pub request: molten_retention_core::peer::ask::RemoteGcClearanceRequest,
    pub control_ref: String,
    pub control_value: preserves::IOValue,
    pub send: crate::node_daemon::ControlLiveSend,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteGcClearanceLiveResponseSend {
    pub response: molten_retention_core::peer::answer::RemoteGcClearanceResponse,
    pub control_ref: String,
    pub control_value: preserves::IOValue,
    pub send: crate::node_daemon::ControlLiveSend,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteGcClearanceLiveImportWorkflow {
    pub import: molten_retention_core::peer::intake::RemoteGcClearanceImport,
    pub workflow: molten_retention_core::peer::relay::RemoteGcClearanceLiveWorkflow,
    pub request_send_receipt_ref: String,
    pub response_send_receipt_ref: String,
}
