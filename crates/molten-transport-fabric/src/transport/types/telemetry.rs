#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServiceSessionInput {
    pub service_id: String,
    pub operation_id: String,
    pub interaction_kind: String,
    pub path_kind: String,
    pub request_ref: String,
    pub response_refs: Vec<String>,
    pub capability_refs: Vec<String>,
    pub policy_refs: Vec<String>,
    pub resource_refs: Vec<String>,
    pub alpn: Option<String>,
    pub peer: Option<String>,
    pub node: Option<String>,
    pub stream_id: Option<String>,
    pub frame_receipt_refs: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServiceSessionDecision {
    pub decision: String,
    pub service_id: String,
    pub operation_id: String,
    pub interaction_kind: String,
    pub path_kind: String,
    pub diagnostics: Vec<String>,
    pub receipt_value: preserves::IOValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NetworkDiagnosticsInput {
    pub nat_class: String,
    pub udp_status: String,
    pub direct_path_status: String,
    pub relay_latency_ms: Option<u64>,
    pub port_map_protocols: Vec<String>,
    pub interface_refs: Vec<String>,
    pub route_refs: Vec<String>,
    pub live_observations_recorded: bool,
    pub diagnostics: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiagnosticDecision {
    pub decision: String,
    pub diagnostics: Vec<String>,
    pub receipt_value: preserves::IOValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectivityProbeInput {
    pub source_node: String,
    pub target_node: String,
    pub expected_endpoint_ref: String,
    pub observed_endpoint_ref: Option<String>,
    pub direct_path_status: String,
    pub relay_path_status: String,
    pub timeout_ms: Option<u64>,
    pub authority_refs: Vec<String>,
    pub policy_refs: Vec<String>,
    pub resource_refs: Vec<String>,
    pub evidence_refs: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PortMappingInput {
    pub mode: String,
    pub requester_ref: Option<String>,
    pub identity_ref: Option<String>,
    pub protocol: String,
    pub external_port: Option<u64>,
    pub internal_port: Option<u64>,
    pub duration_seconds: Option<u64>,
    pub authority_refs: Vec<String>,
    pub policy_refs: Vec<String>,
    pub resource_refs: Vec<String>,
    pub operator_evidence_refs: Vec<String>,
    pub available_protocols: Vec<String>,
}
